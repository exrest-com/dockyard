//! Szczegóły jednego pliku do podglądu z boku.

use crate::{com::{self, Com}, list, path, places, shell, Reply, BIN, COMPUTER, RECENT};
use serde::Serialize;
use std::{
    fs::{self, File, Metadata},
    io::Read,
    os::windows::fs::MetadataExt,
};
use windows::{
    core::Interface,
    Win32::{
        Foundation::PROPERTYKEY,
        Globalization::{MultiByteToWideChar, MULTI_BYTE_TO_WIDE_CHAR_FLAGS},
        Storage::{
            EnhancedStorage::{PKEY_Image_HorizontalSize, PKEY_Image_VerticalSize, PKEY_Media_Duration, PKEY_Video_FrameHeight, PKEY_Video_FrameWidth},
            FileSystem::{FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN},
        },
        UI::Shell::{
            IShellItem2,
            PropertiesSystem::{IPropertyStore, GPS_BESTEFFORT},
        },
    },
};
use words::{pick, say};

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Info {
    pub name: String,
    pub path: String,
    pub kind: String,
    pub size: Option<u64>,
    pub created: Option<i64>,
    pub changed: Option<i64>,
    /// Szerokość i wysokość obrazu albo filmu.
    pub dimensions: Option<(u32, u32)>,
    /// Długość nagrania w sekundach.
    pub duration: Option<f64>,
    /// Ile rzeczy leży w folderze.
    pub items: Option<u32>,
    /// Dokąd prowadzi skrót.
    pub target: Option<String>,
}

pub fn info(path: &str) -> Reply<Info> {
    let _com = Com::new();
    if let Some((_, name)) = [(RECENT, list::recent_name()), (BIN, list::bin_name()), (COMPUTER, list::computer_name())].into_iter().find(|(id, _)| *id == path) {
        return Ok(Info { name: name.into(), path: path.into(), ..Default::default() });
    }
    let path = path::normal(path).ok_or_else(|| pick("To nie jest plik na dysku.", "This is not a file on a drive."))?;
    let about = fs::symlink_metadata(path::raw(&path)).map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => say!("Nie masz dostępu do {}.", "You don't have access to {}.", crate::ops::quoted(&path)),
        _ => say!("{} już nie ma.", "{} no longer exists.", crate::ops::quoted(&path)),
    })?;
    if path::is_root(&path) {
        let drive = places::drives().into_iter().find(|drive| drive.path == path);
        let kind = drive.map_or(pick("Folder w sieci", "Network folder"), |drive| drive.kind.words()).into();
        return Ok(Info { name: list::name_of(&path), kind, items: count(&path), path, ..Default::default() });
    }
    let name = path::last(&path).to_owned();
    let entry = list::entry(path, &name, &about, None);
    let mut info = Info {
        created: list::millis(about.creation_time()),
        items: entry.folder.then(|| count(&entry.path)).flatten(),
        target: target(&entry.path, &about),
        name: entry.name,
        kind: entry.kind,
        size: entry.size,
        changed: entry.changed,
        path: entry.path,
        ..Default::default()
    };
    if !entry.folder && !in_cloud(&about) {
        (info.dimensions, info.duration) = media(&info.path).unwrap_or_default();
    }
    Ok(info)
}

fn target(path: &str, about: &Metadata) -> Option<String> {
    if about.file_type().is_symlink() {
        let goal = fs::read_link(path::raw(path)).ok()?.to_string_lossy().into_owned();
        // Dowiązanie względne liczy się od swojego folderu.
        return path::normal(&goal).or_else(|| path::normal(&path::join(&path::parent(path)?, &goal)));
    }
    (path::extension(path) == "lnk").then(|| shell::target_of(path)).flatten()
}

fn count(folder: &str) -> Option<u32> {
    let entries = fs::read_dir(path::raw(folder)).ok()?.flatten();
    let shown = entries.filter(|entry| entry.metadata().is_ok_and(|about| !list::internal(&about))).count();
    Some(u32::try_from(shown).unwrap_or(u32::MAX))
}

/// Plik jest tylko w chmurze. Zajrzenie do niego ściągnęłoby go w całości.
fn in_cloud(about: &Metadata) -> bool {
    let away = FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0 | FILE_ATTRIBUTE_RECALL_ON_OPEN.0 | FILE_ATTRIBUTE_OFFLINE.0;
    about.file_attributes() & away != 0
}

type Media = (Option<(u32, u32)>, Option<f64>);

/// Rozmiar obrazu i długość nagrania, które Windows czyta z nagłówka pliku.
fn media(path: &str) -> Option<Media> {
    let keys = [PKEY_Image_HorizontalSize, PKEY_Image_VerticalSize, PKEY_Video_FrameWidth, PKEY_Video_FrameHeight, PKEY_Media_Duration];
    let item: IShellItem2 = com::item(path).ok()?.cast().ok()?;
    let store: IPropertyStore = unsafe { item.GetPropertyStoreForKeys(&keys, GPS_BESTEFFORT) }.ok()?;
    let read = |key: &PROPERTYKEY| unsafe { store.GetValue(key) }.ok();
    let pixels = |key| read(key).and_then(|value| u32::try_from(&value).ok()).filter(|n| *n > 0);
    let size = |width, height| pixels(width).zip(pixels(height));
    let length = read(&keys[4]).and_then(|value| u64::try_from(&value).ok()).filter(|n| *n > 0);
    // Setki nanosekund.
    Some((size(&keys[0], &keys[1]).or_else(|| size(&keys[2], &keys[3])), length.map(|n| n as f64 / 1e7)))
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Text {
    pub text: String,
    /// Plik jest dłuższy niż to, co pokazujemy.
    pub cut: bool,
}

const SHOWN: usize = 64 << 10;

/// Początek pliku tekstowego (do 64 KB) albo nic, gdy to nie tekst.
pub fn text(path: &str) -> Option<Text> {
    let path = path::raw(&path::normal(path)?);
    let about = fs::metadata(&path).ok().filter(|about| about.is_file() && !in_cloud(about))?;
    let mut start = Vec::new();
    File::open(path).ok()?.take(SHOWN as u64).read_to_end(&mut start).ok()?;
    let cut = about.file_size() > start.len() as u64;
    Some(Text { text: decode(&start, cut)?, cut })
}

/// `cut`: dalszy ciąg jest w pliku, więc ostatnia litera może być przecięta w połowie.
fn decode(bytes: &[u8], cut: bool) -> Option<String> {
    let wide = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest.as_chunks().0.iter().map(|pair| unit(*pair)).collect();
        // Połówka znaku na końcu zniknie, w środku zostanie znakiem zapytania.
        let units = match units.split_last() {
            Some((0xD800..=0xDBFF, whole)) if cut => whole,
            _ => &units,
        };
        String::from_utf16_lossy(units)
    };
    let text = match bytes {
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] => utf8(rest, cut)?,
        _ => utf8(bytes, cut).or_else(|| polish(bytes))?,
    };
    readable(&text).then_some(text)
}

fn utf8(bytes: &[u8], cut: bool) -> Option<String> {
    let whole = match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(e) if cut && e.error_len().is_none() => std::str::from_utf8(&bytes[..e.valid_up_to()]).ok()?,
        Err(_) => return None,
    };
    Some(whole.to_owned())
}

/// Stare polskie pliki: Windows-1250. Każdy ciąg bajtów coś w nim znaczy, więc wymagamy, żeby nie było w nim ani jednego
/// znaku, którego nikt nie pisze.
fn polish(bytes: &[u8]) -> Option<String> {
    if bytes.iter().any(|b| matches!(b, 0..=8 | 0x0B | 0x0E..=0x1F | 0x7F | 0x81 | 0x83 | 0x88 | 0x90 | 0x98)) {
        return None;
    }
    let mut wide = vec![0u16; bytes.len()];
    let count = unsafe { MultiByteToWideChar(1250, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, Some(&mut wide)) };
    (count > 0).then(|| String::from_utf16_lossy(&wide[..count as usize]))
}

/// Zera i znaki sterujące znaczą, że to program albo obrazek, choć przypadkiem da się go odczytać.
fn readable(text: &str) -> bool {
    let odd = text.chars().filter(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r' | '\u{c}' | '\u{1b}' | '\u{85}')).count();
    !text.contains('\0') && odd * 200 <= text.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temp::Temp;

    #[test]
    fn text_in_every_common_encoding() {
        let zolw = "Żółć\r\nąę";
        let wide = |unit: fn(u16) -> [u8; 2]| zolw.encode_utf16().flat_map(unit).collect::<Vec<u8>>();
        for bytes in [
            zolw.as_bytes().to_vec(),
            [b"\xEF\xBB\xBF", zolw.as_bytes()].concat(),
            [b"\xFF\xFE".to_vec(), wide(u16::to_le_bytes)].concat(),
            [b"\xFE\xFF".to_vec(), wide(u16::to_be_bytes)].concat(),
            b"\xAF\xF3\xB3\xE6\r\n\xB9\xEA".to_vec(),
        ] {
            assert_eq!(decode(&bytes, false).as_deref(), Some(zolw), "{bytes:x?}");
        }
        assert_eq!(decode(b"", false).as_deref(), Some(""));
        for binary in [&b"MZ\x90\0\x03\0"[..], b"\x89PNG\r\n\x1a\n\0\0", b"a\0b", b"%PDF-1.7\n\xb5\xed\xae\xfb\x01\x02"] {
            assert_eq!(decode(binary, false), None, "{binary:x?}");
        }
    }

    #[test]
    fn long_text_is_cut_between_letters() {
        let temp = Temp::new("tekst");
        let text = text(&temp.file("długi.txt", &format!("a{}", "ż".repeat(SHOWN)))).unwrap();
        assert!(text.cut && text.text.ends_with('ż') && text.text.len() == SHOWN - 1);
        let short = super::text(&temp.file("krótki.md", "# Nagłówek")).unwrap();
        assert_eq!(short, Text { text: "# Nagłówek".into(), cut: false });
        assert_eq!((super::text(&temp.0), super::text(&temp.at("brak")), super::text("bin:")), (None, None, None));
    }

    #[test]
    fn details_of_a_picture_a_recording_and_a_folder() {
        let temp = Temp::new("szczegóły");
        // Najmniejszy BMP: 3 na 2 piksele.
        let mut bmp = b"BM\x4e\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0\x03\0\0\0\x02\0\0\0\x01\0\x18\0".to_vec();
        bmp.resize(78, 0);
        fs::write(temp.at("obraz.bmp"), bmp).unwrap();
        let picture = info(&temp.at("obraz.bmp")).unwrap();
        assert_eq!((picture.dimensions, picture.size, picture.duration), (Some((3, 2)), Some(78), None));
        assert!(picture.created.is_some() && picture.changed.is_some() && !picture.kind.is_empty());

        // Dwie sekundy ciszy.
        let bytes = 16_000u32;
        let wav = [&b"RIFF"[..], &(36 + bytes).to_le_bytes(), b"WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data", &bytes.to_le_bytes(), &vec![128; bytes as usize]].concat();
        fs::write(temp.at("cisza.wav"), wav).unwrap();
        let sound = info(&temp.at("cisza.wav")).unwrap();
        assert!((sound.duration.unwrap() - 2.0).abs() < 0.1);

        shell::tests::link(&temp.at("obraz.lnk"), &temp.at("obraz.bmp"));
        let link = info(&temp.at("obraz.lnk")).unwrap();
        assert_eq!((link.name.as_str(), link.target), ("obraz", Some(temp.at("obraz.bmp"))));
        assert_eq!(info(&temp.0).unwrap().items, Some(3));
        assert_eq!(info(r"C:\").unwrap().kind, "Dysk lokalny");
        assert_eq!(info(&temp.at("nie ma")).unwrap_err(), "„nie ma” już nie ma.");
        assert_eq!(info(BIN).unwrap().name, "Kosz");
    }
}
