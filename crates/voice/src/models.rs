//! Pliki rozpoznawania mowy: skąd je wziąć i jak bezpiecznie rozłożyć w folderze.

use bzip2::read::BzDecoder;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    cell::Cell,
    fs,
    io::{self, Read, Write},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{HSTRING, PCWSTR},
    Foundation::Uri,
    Storage::Streams::{Buffer, DataReader, IInputStream, InputStreamOptions},
    Web::Http::{
        Filters::{HttpBaseProtocolFilter, HttpCacheWriteBehavior},
        HttpClient, HttpCompletionOption,
    },
    Win32::Storage::FileSystem::GetDiskFreeSpaceExW,
};
use windows_future::AsyncStatus;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct File {
    pub name: &'static str,
    pub url: &'static str,
    /// Rozmiar pobieranego pliku w bajtach.
    pub size: u64,
    /// Ze strony wydania na GitHubie.
    pub sha256: &'static str,
    /// Co wyjąć z archiwum; puste = plik zostaje, jak jest.
    #[serde(skip)]
    unpack: &'static [&'static str],
}

/// To, co użytkownik powinien zobaczyć przed kliknięciem „Pobierz”.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Package {
    pub name: &'static str,
    pub source: &'static str,
    /// Ile bajtów zostanie pobranych.
    pub download: u64,
    /// Tyle wolnego miejsca trzeba na czas instalacji; potem zostaje ok. 700 MB.
    pub disk: u64,
    pub files: &'static [File],
}

const FILES: [File; 3] = [
    File {
        name: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2",
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2",
        size: 488_251_891,
        sha256: "a2bc508667e1016024d4a335627c1f3d866a0b9e70a2279fed299b18e756e3d1",
        unpack: &["encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"],
    },
    File {
        name: "silero_vad.onnx",
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.onnx",
        size: 643_854,
        sha256: "9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6",
        unpack: &[],
    },
    File {
        name: "sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts.tar.bz2",
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-x64-shared-MD-Release-no-tts.tar.bz2",
        size: 27_600_878,
        sha256: "1499cb2ef70798fec2cd9061ef7d632b4cd437bb6505d253d19f8fa4156bba24",
        unpack: &["sherpa-onnx-c-api.dll", "onnxruntime.dll", "onnxruntime_providers_shared.dll"],
    },
];

/// Archiwa i ich zawartość leżą na dysku jednocześnie.
const DISK: u64 = 1_400_000_000;

pub fn package() -> Package {
    Package {
        name: words::pick("Rozpoznawanie mowy (Parakeet TDT 0.6b v3, silero VAD, sherpa-onnx 2.0.4)", "Speech recognition (Parakeet TDT 0.6b v3, silero VAD, sherpa-onnx 2.0.4)"),
        source: "github.com/k2-fsa/sherpa-onnx",
        download: FILES.iter().map(|file| file.size).sum(),
        disk: DISK,
        files: &FILES,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Downloading,
    Verifying,
    Unpacking,
}

/// W obrębie etapu `done` rośnie od 0 do `total` (bajty).
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Progress {
    pub stage: Stage,
    pub done: u64,
    pub total: u64,
}

/// Tyle musi być w gotowym folderze.
const NEEDED: [&str; 7] = [
    "encoder.int8.onnx",
    "decoder.int8.onnx",
    "joiner.int8.onnx",
    "tokens.txt",
    "silero_vad.onnx",
    "sherpa-onnx-c-api.dll",
    "onnxruntime.dll",
];
/// Przy rozpoznawaniu na procesorze można się bez tego obejść.
const OPTIONAL: [&str; 1] = ["onnxruntime_providers_shared.dll"];
/// Nazwy i rozmiary po instalacji. Ucięty plik modelu wywróciłby bibliotekę razem z programem.
const MANIFEST: &str = "manifest.txt";

/// Po tylu sekundach bez ani jednego bajtu uznajemy, że połączenie padło.
const STALL: Duration = Duration::from_secs(60);
const CHUNK: usize = 256 * 1024;
/// Tyle dajemy antywirusowi na obejrzenie świeżych plików, zanim uznamy, że folderu nie da się przenieść.
const BUSY: Duration = Duration::from_secs(10);

fn cancelled() -> &'static str {
    words::pick("Pobieranie przerwane.", "Download stopped.")
}

pub fn installed(dir: &Path) -> bool {
    let Ok(manifest) = fs::read_to_string(dir.join(MANIFEST)) else { return false };
    let listed: Vec<(&str, u64)> =
        manifest.lines().filter_map(|line| line.split_once(' ').and_then(|(name, size)| Some((name, size.parse().ok()?)))).collect();
    NEEDED.iter().all(|needed| listed.iter().any(|(name, _)| name == needed))
        && listed.iter().all(|(name, size)| fs::metadata(dir.join(name)).is_ok_and(|file| file.is_file() && file.len() == *size))
}

/// Pobiera do folderu obok i przenosi go na miejsce dopiero, gdy wszystko się zgadza. Po błędzie
/// lub przerwaniu zaczyna się od nowa. Blokuje, więc wołać w osobnym wątku.
pub fn download(dir: &Path, progress: &mut dyn FnMut(Progress), cancel: &AtomicBool) -> Result<(), String> {
    if installed(dir) {
        return Ok(());
    }
    // Resztki po przerwanej próbie też zajmują miejsce.
    let _ = fs::remove_dir_all(beside(dir, ".part"));
    if let Some(message) = free_space(dir).and_then(|free| shortage(free, DISK)) {
        return Err(message);
    }
    install(dir, &FILES, &mut |url| Web::open(url, cancel), progress, cancel)
}

/// Usuwa pobrane pliki. Cudzych nie rusza.
pub fn remove(dir: &Path) -> Result<(), String> {
    let _ = fs::remove_dir_all(beside(dir, ".part"));
    clear(dir).map_err(|error| words::say!("Nie udało się usunąć rozpoznawania mowy: {error}", "Could not delete speech recognition: {error}"))
}

fn beside(dir: &Path, ending: &str) -> PathBuf {
    let mut path = dir.as_os_str().to_owned();
    path.push(ending);
    PathBuf::from(path)
}

fn clear(dir: &Path) -> io::Result<()> {
    // Manifest najpierw: folder w połowie usunięty nie może uchodzić za gotowy.
    for name in [MANIFEST].iter().chain(&NEEDED).chain(&OPTIONAL) {
        let path = dir.join(name);
        let gone = fs::remove_file(&path).or_else(|error| {
            // Wczytanej biblioteki Windows nie usunie, ale pozwala ją przenieść; znika później.
            let aside = beside(dir, &format!(".old-{}-{name}", std::process::id()));
            if name.ends_with(".dll") { fs::rename(&path, aside) } else { Err(error) }
        });
        match gone {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    let _ = fs::remove_dir(dir);
    sweep(dir);
    Ok(())
}

/// Sprząta biblioteki odstawione przez wcześniejsze [`clear`].
fn sweep(dir: &Path) {
    let (Some(parent), Some(name)) = (dir.parent(), dir.file_name()) else { return };
    let prefix = format!("{}.old-", name.to_string_lossy());
    for entry in fs::read_dir(parent).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(&prefix) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Wolne bajty na dysku, na którym ma powstać `dir`.
fn free_space(dir: &Path) -> Option<u64> {
    let dir = std::path::absolute(dir).ok()?;
    let existing = dir.ancestors().find(|path| path.is_dir())?;
    let wide: Vec<u16> = existing.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0;
    unsafe { GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

fn shortage(free: u64, needed: u64) -> Option<String> {
    let megabytes = |bytes: u64| bytes.div_ceil(1_000_000);
    (free < needed).then(|| {
        words::say!(
            "Za mało miejsca na dysku: potrzeba {} MB, brakuje {} MB.",
            "Not enough disk space: {} MB needed, {} MB missing.",
            megabytes(needed),
            megabytes(needed - free)
        )
    })
}

fn install<R: Read>(
    dir: &Path,
    files: &[File],
    open: &mut dyn FnMut(&str) -> io::Result<R>,
    progress: &mut dyn FnMut(Progress),
    cancel: &AtomicBool,
) -> Result<(), String> {
    let staging = beside(dir, ".part");
    let _ = fs::remove_dir_all(&staging);
    let result = fill(&staging, files, open, progress, cancel).and_then(|()| {
        clear(dir)?;
        patiently(BUSY, cancel, &mut || fs::rename(&staging, dir))
    });
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result.map_err(|error| {
        if cancel.load(Ordering::SeqCst) {
            cancelled().into()
        } else {
            words::say!("Nie udało się pobrać rozpoznawania mowy: {error}", "Could not download speech recognition: {error}")
        }
    })
}

/// Ponawia, dopóki się nie uda albo nie minie `limit`.
fn patiently(limit: Duration, cancel: &AtomicBool, attempt: &mut dyn FnMut() -> io::Result<()>) -> io::Result<()> {
    let since = Instant::now();
    loop {
        match attempt() {
            Err(_) if since.elapsed() < limit => {}
            result => return result,
        }
        check(cancel)?;
        thread::sleep(Duration::from_millis(200).min(limit));
    }
}

/// Przepisuje strumień kawałkami, pozwalając przerwać. `each` dostaje każdy kawałek.
fn pump(source: &mut dyn Read, cancel: &AtomicBool, each: &mut dyn FnMut(&[u8]) -> io::Result<()>) -> io::Result<()> {
    let mut chunk = vec![0; CHUNK];
    loop {
        check(cancel)?;
        let read = source.read(&mut chunk)?;
        if read == 0 {
            return Ok(());
        }
        each(&chunk[..read])?;
    }
}

fn fill<R: Read>(
    staging: &Path,
    files: &[File],
    open: &mut dyn FnMut(&str) -> io::Result<R>,
    progress: &mut dyn FnMut(Progress),
    cancel: &AtomicBool,
) -> io::Result<()> {
    fs::create_dir_all(staging)?;
    let total: u64 = files.iter().map(|file| file.size).sum();
    let mut report = |stage, done| progress(Progress { stage, done, total });

    let mut done = 0;
    for file in files {
        let mut out = fs::File::create(staging.join(file.name))?;
        let mut size = 0;
        pump(&mut open(file.url)?, cancel, &mut |chunk| {
            size += chunk.len() as u64;
            if size > file.size {
                return Err(io::Error::other(words::say!("plik {} ma zły rozmiar", "file {} has the wrong size", file.name)));
            }
            out.write_all(chunk)?;
            report(Stage::Downloading, done + size);
            Ok(())
        })?;
        if size != file.size {
            return Err(io::Error::other(words::say!("plik {} ma zły rozmiar", "file {} has the wrong size", file.name)));
        }
        out.sync_all()?;
        done += size;
    }

    let mut done = 0;
    for file in files {
        let mut hash = Sha256::new();
        pump(&mut fs::File::open(staging.join(file.name))?, cancel, &mut |chunk| {
            hash.update(chunk);
            done += chunk.len() as u64;
            report(Stage::Verifying, done);
            Ok(())
        })?;
        let digest: String = hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
        if digest != file.sha256 {
            return Err(io::Error::other(words::say!("plik {} jest uszkodzony (zła suma kontrolna)", "file {} is damaged (wrong checksum)", file.name)));
        }
    }

    let mut done = 0;
    for file in files {
        if !file.unpack.is_empty() {
            let archive = staging.join(file.name);
            unpack(&archive, staging, file.unpack, cancel, &mut |read| report(Stage::Unpacking, done + read))?;
            fs::remove_file(&archive)?;
        }
        done += file.size;
        report(Stage::Unpacking, done);
    }

    let mut manifest = String::new();
    for name in NEEDED.iter().chain(&OPTIONAL) {
        match fs::metadata(staging.join(name)) {
            Ok(found) if found.len() > 0 => manifest.push_str(&format!("{name} {}\n", found.len())),
            _ if OPTIONAL.contains(name) => {}
            _ => return Err(io::Error::other(words::say!("w pobranych plikach brakuje {name}", "the downloaded files have no {name}"))),
        }
    }
    fs::write(staging.join(MANIFEST), manifest)
}

/// Liczy przeczytane bajty archiwum, żeby było widać postęp rozpakowywania.
struct Counted<'a, R>(R, &'a Cell<u64>);

impl<R: Read> Read for Counted<'_, R> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let read = self.0.read(into)?;
        self.1.set(self.1.get() + read as u64);
        Ok(read)
    }
}

/// Wyjmuje tylko wskazane pliki, po samej nazwie. Ścieżki z archiwum nie mają więc żadnego
/// wpływu na to, gdzie coś powstanie; dowiązania i inne dziwne wpisy pomijamy.
fn unpack(archive: &Path, into: &Path, wanted: &[&str], cancel: &AtomicBool, progress: &mut dyn FnMut(u64)) -> io::Result<()> {
    let read = Cell::new(0);
    let mut archive = tar::Archive::new(BzDecoder::new(Counted(fs::File::open(archive)?, &read)));
    for entry in archive.entries()? {
        check(cancel)?;
        progress(read.get());
        let mut entry = entry?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path()?;
        let Some(name) = wanted.iter().find(|name| path.file_name().is_some_and(|found| found == **name)) else { continue };
        let mut out = fs::File::create(into.join(name))?;
        pump(&mut entry, cancel, &mut |chunk| {
            progress(read.get());
            out.write_all(chunk)
        })?;
    }
    Ok(())
}

fn check(cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::SeqCst) {
        return Err(io::Error::other(cancelled()));
    }
    Ok(())
}

/// Pobieranie przez WinRT: bierze ustawienia sieci i pośrednika z Windows.
struct Web<'a> {
    stream: IInputStream,
    buffer: Buffer,
    cancel: &'a AtomicBool,
    _client: HttpClient,
}

/// Czeka na operację WinRT tak, żeby dało się ją przerwać.
macro_rules! wait {
    ($operation:expr, $cancel:expr) => {{
        let operation = $operation.map_err(network)?;
        let since = Instant::now();
        while operation.Status().map_err(network)? == AsyncStatus::Started {
            if $cancel.load(Ordering::SeqCst) || since.elapsed() > STALL {
                let _ = operation.Cancel();
                check($cancel)?;
                return Err(io::Error::other(words::pick("serwer przestał odpowiadać", "the server stopped responding")));
            }
            thread::sleep(Duration::from_millis(5));
        }
        operation.GetResults().map_err(network)?
    }};
}

fn network(error: windows::core::Error) -> io::Error {
    io::Error::other(words::say!("brak połączenia ({})", "no connection ({})", error.message().trim_end()))
}

impl<'a> Web<'a> {
    fn open(url: &str, cancel: &'a AtomicBool) -> io::Result<Self> {
        // Bez tego Windows zostawiłby w pamięci podręcznej drugą kopię pół gigabajta.
        let filter = HttpBaseProtocolFilter::new().map_err(network)?;
        filter.CacheControl().and_then(|cache| cache.SetWriteBehavior(HttpCacheWriteBehavior::NoCache)).map_err(network)?;
        let client = HttpClient::Create(&filter).map_err(network)?;
        let uri = Uri::CreateUri(&HSTRING::from(url)).map_err(network)?;
        let response = wait!(client.GetWithOptionAsync(&uri, HttpCompletionOption::ResponseHeadersRead), cancel);
        if !response.IsSuccessStatusCode().map_err(network)? {
            let status = response.StatusCode().map_err(network)?.0;
            return Err(io::Error::other(words::say!("serwer odpowiedział błędem {status}", "the server answered with an error {status}")));
        }
        let content = response.Content().map_err(network)?;
        let stream = wait!(content.ReadAsInputStreamAsync(), cancel);
        let buffer = Buffer::Create(256 * 1024).map_err(network)?;
        Ok(Web { stream, buffer, cancel, _client: client })
    }
}

impl Read for Web<'_> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let wanted = into.len().min(256 * 1024) as u32;
        let buffer = wait!(self.stream.ReadAsync(&self.buffer, wanted, InputStreamOptions::Partial), self.cancel);
        let length = buffer.Length().map_err(network)? as usize;
        if length > 0 {
            DataReader::FromBuffer(&buffer).and_then(|reader| reader.ReadBytes(&mut into[..length])).map_err(network)?;
        }
        Ok(length)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bzip2::{write::BzEncoder, Compression};

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dockyard-voice-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn archive(entries: &[&str]) -> Vec<u8> {
        let mut tar = tar::Builder::new(BzEncoder::new(Vec::new(), Compression::fast()));
        for name in entries {
            let mut header = tar::Header::new_gnu();
            // Nazwę wpisujemy wprost, bo `Builder` sam nie przepuści `..`.
            header.as_gnu_mut().unwrap().name[..name.len()].copy_from_slice(name.as_bytes());
            header.set_size(4);
            header.set_mode(0o644);
            header.set_entry_type(tar::EntryType::Regular);
            header.set_cksum();
            tar.append(&header, &b"dane"[..]).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    }

    fn file(name: &'static str, data: &[u8], unpack: &'static [&'static str]) -> File {
        let sha: String = Sha256::digest(data).iter().map(|byte| format!("{byte:02x}")).collect();
        File { name, url: name, size: data.len() as u64, sha256: sha.leak(), unpack }
    }

    /// Podróbka paczki z tymi samymi nazwami w środku co prawdziwa.
    fn fake(models: &[u8], libraries: &[u8]) -> [File; 3] {
        [
            file("m.tar.bz2", models, FILES[0].unpack),
            file("silero_vad.onnx", b"vad", &[]),
            file("l.tar.bz2", libraries, FILES[2].unpack),
        ]
    }

    #[test]
    fn folder_appears_only_complete_and_nothing_escapes() {
        let root = folder("install");
        let dir = root.join("models");
        let models = archive(&["m/encoder.int8.onnx", "m/decoder.int8.onnx", "../joiner.int8.onnx", "../../tokens.txt", "../evil.txt", "m/onnxruntime.dll"]);
        let libraries = archive(&["x/lib/sherpa-onnx-c-api.dll", "x/lib/onnxruntime.dll", "x/bin/inny.exe"]);
        let files = fake(&models, &libraries);
        let run = |files: &[File], cancel: bool, stages: &mut Vec<Stage>| {
            let mut open = |url: &str| {
                Ok(io::Cursor::new(match url {
                    "m.tar.bz2" => models.clone(),
                    "l.tar.bz2" => libraries.clone(),
                    _ => b"vad".to_vec(),
                }))
            };
            let mut report = |progress: Progress| {
                assert!(progress.done <= progress.total);
                if stages.last() != Some(&progress.stage) {
                    stages.push(progress.stage);
                }
            };
            install(&dir, files, &mut open, &mut report, &AtomicBool::new(cancel))
        };

        let mut wrong = files;
        wrong[1].sha256 = "00";
        assert!(run(&wrong, false, &mut Vec::new()).unwrap_err().contains("suma"));
        wrong[1] = File { size: 2, ..files[1] };
        assert!(run(&wrong, false, &mut Vec::new()).unwrap_err().contains("rozmiar"));
        assert_eq!(run(&files, true, &mut Vec::new()).unwrap_err(), cancelled());
        assert!(run(&files[..2], false, &mut Vec::new()).unwrap_err().contains("brakuje sherpa"));
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0, "po błędzie nie zostaje nic");

        let mut stages = Vec::new();
        run(&files, false, &mut stages).unwrap();
        assert_eq!(stages, [Stage::Downloading, Stage::Verifying, Stage::Unpacking]);
        assert!(installed(&dir));
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1, "nic poza folderem");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), NEEDED.len() + 1, "tylko potrzebne i manifest");

        fs::write(dir.join("tokens.txt"), "u").unwrap();
        assert!(!installed(&dir), "ucięty plik to brak instalacji");

        fs::write(dir.join("moje.txt"), "nie ruszać").unwrap();
        remove(&dir).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_file(dir.join("moje.txt")).unwrap();
        remove(&dir).unwrap();
        assert!(!dir.exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn folder_held_by_antivirus_is_moved_later() {
        let root = folder("antivirus");
        let (from, to) = (root.join("a"), root.join("b"));
        fs::create_dir(&from).unwrap();
        fs::write(from.join("plik"), "dane").unwrap();
        let mut held = Some(fs::File::open(from.join("plik")).unwrap());
        let mut tries = 0;
        let mut attempt = || {
            tries += 1;
            if tries == 3 {
                held = None;
            }
            fs::rename(&from, &to)
        };
        patiently(Duration::from_secs(5), &AtomicBool::new(false), &mut attempt).unwrap();
        assert_eq!(tries, 3);
        assert!(to.join("plik").exists());

        let mut never = || Err(io::Error::other("zajęty"));
        assert!(patiently(Duration::from_millis(50), &AtomicBool::new(false), &mut never).is_err());
        assert!(patiently(BUSY, &AtomicBool::new(true), &mut never).unwrap_err().to_string().contains("przerwane"));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn loaded_library_does_not_block_removal() {
        use windows::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
        let root = folder("loaded");
        let dir = root.join("models");
        fs::create_dir_all(&dir).unwrap();
        // Dowolna mała biblioteka systemowa udaje naszą.
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        // Zostaje w procesie do końca, więc nie pod nazwą, której szuka test w `sherpa`.
        let dll = dir.join("sherpa-onnx-c-api.dll");
        fs::copy(system.join("version.dll"), &dll).unwrap();
        unsafe { LoadLibraryExW(&HSTRING::from(dll.as_os_str()), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.unwrap();
        assert!(fs::remove_file(&dll).is_err(), "wczytanej nie da się usunąć");
        remove(&dir).unwrap();
        assert!(!dir.exists());
    }

    #[test]
    fn missing_disk_space_is_counted() {
        assert_eq!(shortage(1_400_000_000, DISK), None);
        let message = shortage(1_000_000_000, DISK).unwrap();
        assert!(message.contains("potrzeba 1400 MB, brakuje 400 MB"), "{message}");
        assert!(free_space(&std::env::temp_dir().join("nie/ma/tego")).is_some());
    }

    #[test]
    fn package_is_described_for_the_settings_window() {
        let package = package();
        assert_eq!(package.download, 516_496_623);
        assert_eq!(package.files.len(), 3);
        assert!(package.files.iter().all(|file| file.url.starts_with("https://github.com/k2-fsa/") && file.sha256.len() == 64));
    }
}
