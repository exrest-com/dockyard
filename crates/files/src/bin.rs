//! Kosz: co w nim leży, skąd przyszło i czy zmieści się więcej.

use crate::{com, list, path, Entry, Reply};
use std::{
    collections::HashSet,
    fs,
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
};
use windows::{
    core::{w, Interface, Result, GUID, HSTRING, PCWSTR},
    Win32::{
        Foundation::{FILETIME, PROPERTYKEY},
        Storage::{
            EnhancedStorage::PKEY_ItemNameDisplay,
            FileSystem::{GetDiskFreeSpaceExW, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW},
        },
        System::Registry::{RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD},
        UI::Shell::{BHID_EnumItems, FOLDERID_RecycleBinFolder, IEnumShellItems, IShellItem, IShellItem2, SHGetKnownFolderItem, KF_FLAG_DEFAULT, SIGDN_FILESYSPATH},
    },
};
use words::{pick, say};

/// `System.Recycle.DeletedFrom` i `System.Recycle.DateDeleted`; skrzynka `windows` ich nie ma.
const BIN: GUID = GUID::from_u128(0x9b174b33_40ff_11d2_a27e_00c04fc30871);
const FROM: PROPERTYKEY = PROPERTYKEY { fmtid: BIN, pid: 2 };
const WHEN: PROPERTYKEY = PROPERTYKEY { fmtid: BIN, pid: 3 };

pub struct Binned {
    pub item: IShellItem2,
    /// Plik w Koszu, na przykład `C:\$Recycle.Bin\…\$RABC.txt`.
    pub path: String,
    pub name: String,
    pub place: String,
}

impl Binned {
    fn new(item: IShellItem) -> Option<Self> {
        let item: IShellItem2 = item.cast().ok()?;
        let text = |key: &PROPERTYKEY| unsafe { item.GetString(key) }.ok().map(com::take).filter(|text| !text.is_empty());
        let (name, place) = (text(&PKEY_ItemNameDisplay)?, text(&FROM)?);
        Some(Binned { path: path::normal(&com::shown(&item, SIGDN_FILESYSPATH)?)?, name, place, item })
    }

    /// Miejsce sprzed usunięcia. Nazwa pochodzi z pliku w Koszu, więc przechodzi to samo sito co ścieżki ze strony.
    pub fn home(&self) -> Option<String> {
        path::normal(&path::join(&path::long(&self.place), &self.name)).filter(|home| path::last(home) == self.name)
    }
}

pub fn contents() -> Reply<Vec<Binned>> {
    let read = || unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut found = Vec::new();
        loop {
            let mut slots = [const { None }; 32];
            let mut count = 0;
            let _ = items.Next(&mut slots, Some(&mut count));
            if count == 0 {
                break Ok::<_, windows::core::Error>(found);
            }
            found.extend(slots.into_iter().flatten().filter_map(Binned::new));
        }
    };
    read().map_err(|_| pick("Nie udało się zajrzeć do Kosza.", "Could not look into the Recycle Bin.").into())
}

pub fn entries() -> Reply<Vec<Entry>> {
    let entry = |binned: Binned| {
        let about = fs::symlink_metadata(path::raw(&binned.path)).ok()?;
        let deleted = unsafe { binned.item.GetFileTime(&WHEN) }.ok();
        let mut entry = list::entry(binned.path, &binned.name, &about, Some(binned.place));
        entry.changed = deleted.and_then(|time| list::millis(ticks(time)));
        Some(entry)
    };
    Ok(contents()?.into_iter().filter_map(entry).collect())
}

pub fn ticks(time: FILETIME) -> u64 {
    (time.dwHighDateTime as u64) << 32 | time.dwLowDateTime as u64
}

const MEGABYTE: u64 = 1 << 20;
/// Dłuższych ścieżek Kosz nie przyjmuje. Folder z choć jedną taką w środku Windows opróżniałby plik po pliku.
const LONGEST: usize = 259;

/// Dlaczego tych rzeczy nie da się przenieść do Kosza. Windows w takiej sytuacji usuwa na stałe i nie zawsze o tym
/// uprzedza: `PreDeleteItem` dostaje flagę Kosza także wtedy, gdy plik się w nim nie mieści. Dlatego liczymy sami.
pub fn refuses(paths: &[String]) -> Option<String> {
    let mut sums: Vec<(Volume, u64)> = Vec::new();
    for path in paths {
        let own = path::real_place(path);
        if path::drive_kind(&own) != path::FIXED {
            return Some(say!("Na tym dysku nie ma Kosza, więc {} zniknęłoby na stałe. Nic nie zostało usunięte.", "This drive has no Recycle Bin, so {} would be deleted permanently. Nothing was deleted.", crate::ops::quoted(path)));
        }
        let Some((size, longest)) = weight(path) else {
            return Some(say!("Nie da się zajrzeć do wszystkich folderów w {}, więc nie wiadomo, czy zmieści się w Koszu. Nic nie zostało usunięte.", "Some folders in {} can't be opened, so there is no way to tell if it fits in the Recycle Bin. Nothing was deleted.", crate::ops::quoted(path)));
        };
        if longest > LONGEST {
            return Some(say!("Ścieżki w {} są za długie dla Kosza, więc pliki zniknęłyby na stałe. Nic nie zostało usunięte. Skróć nazwy folderów i spróbuj ponownie.", "The paths in {} are too long for the Recycle Bin, so the files would be deleted permanently. Nothing was deleted. Shorten the folder names and try again.", crate::ops::quoted(path)));
        }
        let Some(volume) = Volume::of(&own) else {
            return Some(pick("Nie udało się sprawdzić Kosza na tym dysku, więc nic nie zostało usunięte.", "Could not check the Recycle Bin on this drive, so nothing was deleted.").into());
        };
        match sums.iter_mut().find(|(known, _)| known.id == volume.id) {
            Some((_, sum)) => *sum += size,
            None => sums.push((volume, size)),
        }
    }
    sums.iter().find_map(|(volume, size)| volume.refuses(*size))
}

struct Volume {
    root: String,
    /// `{…}` z nazwy woluminu; pod nim Windows trzyma ustawienia Kosza.
    id: String,
}

impl Volume {
    fn of(path: &str) -> Option<Self> {
        let mut root = vec![0u16; path.encode_utf16().count() + 8];
        let mut name = [0u16; 64];
        unsafe {
            GetVolumePathNameW(&HSTRING::from(path), &mut root).ok()?;
            GetVolumeNameForVolumeMountPointW(PCWSTR(root.as_ptr()), &mut name).ok()?;
        }
        let name = text(&name);
        let id = name.get(name.find('{')?..=name.find('}')?)?.to_owned();
        Some(Volume { root: text(&root), id })
    }

    fn refuses(&self, size: u64) -> Option<String> {
        let settings = format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{}", self.id);
        let policy = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
        let off = |root, key: &str, name| number(root, key, name).is_some_and(|n| n != 0);
        let drive = self.root.trim_end_matches('\\');
        if off(HKEY_CURRENT_USER, &settings, w!("NukeOnDelete"))
            || off(HKEY_CURRENT_USER, policy, w!("NoRecycleFiles"))
            || off(HKEY_LOCAL_MACHINE, policy, w!("NoRecycleFiles"))
        {
            return Some(say!("Kosz na dysku {drive} jest wyłączony, więc pliki zniknęłyby na stałe. Nic nie zostało usunięte.", "The Recycle Bin on drive {drive} is turned off, so the files would be deleted permanently. Nothing was deleted."));
        }
        let room = match number(HKEY_CURRENT_USER, &settings, w!("MaxCapacity")) {
            Some(megabytes) => megabytes as u64 * MEGABYTE,
            // Z tego dysku nikt jeszcze nic nie usuwał. Windows przydzieli Koszowi trochę ponad 5%.
            None => self.total()? / 20,
        };
        (size >= room).then(|| {
            say!("Kosz na dysku {drive} mieści {}, a to zajmuje {}, więc zniknęłoby na stałe. Nic nie zostało usunięte. Pojemność zmienisz we właściwościach Kosza.", "The Recycle Bin on drive {drive} holds {} and this takes up {}, so it would be deleted permanently. Nothing was deleted. You can change the size in the Recycle Bin properties.", amount(room), amount(size))
        })
    }

    fn total(&self) -> Option<u64> {
        let mut total = 0;
        unsafe { GetDiskFreeSpaceExW(&HSTRING::from(&self.root), None, Some(&mut total), None) }.ok()?;
        Some(total)
    }
}

fn text(raw: &[u16]) -> String {
    String::from_utf16_lossy(raw.split(|c| *c == 0).next().unwrap_or_default())
}

fn number(root: HKEY, key: &str, name: PCWSTR) -> Option<u32> {
    let (mut value, mut size) = (0u32, 4u32);
    let read = unsafe { RegGetValueW(root, &HSTRING::from(key), name, RRF_RT_REG_DWORD, None, Some(&mut value as *mut u32 as _), Some(&mut size)) };
    read.is_ok().then_some(value)
}

/// Zaokrąglone tak, żeby „mieści 4 MB, a to zajmuje 4 MB” się nie zdarzyło: rozmiar w górę, w liczbach całkowitych.
fn amount(bytes: u64) -> String {
    match bytes.div_ceil(MEGABYTE) {
        megabytes @ 0..10240 => format!("{megabytes} MB"),
        megabytes => format!("{} GB", megabytes.div_ceil(1024)),
    }
}

/// Ile miejsca zajmie w Koszu, raczej z górką (każdy plik i folder liczymy pełnymi blokami), i najdłuższa ścieżka w środku.
/// Nic, gdy do któregoś folderu nie ma dostępu: Windows zabrałby go razem z resztą, a my nie znamy jego rozmiaru.
fn weight(path: &str) -> Option<(u64, usize)> {
    const BLOCK: u64 = 4096;
    let of = |about: &fs::Metadata| about.file_size().div_ceil(BLOCK).saturating_mul(BLOCK).saturating_add(BLOCK);
    let start = path::raw(path);
    let mut longest = path.encode_utf16().count();
    let extra = start.as_os_str().encode_wide().count() - longest;
    let Ok(about) = fs::symlink_metadata(&start) else { return Some((0, longest)) };
    let mut sum = of(&about);
    let whole = !about.is_dir()
        || path::walk(start, |entry, about| {
            sum = sum.saturating_add(of(about));
            longest = longest.max(entry.path().as_os_str().encode_wide().count() - extra);
            true
        });
    whole.then_some((sum, longest))
}

/// Element Kosza dla każdej ścieżki, której szukamy.
pub fn find(paths: &[String]) -> Reply<Vec<Binned>> {
    let wanted: HashSet<String> = paths.iter().map(|path| path.to_lowercase()).collect();
    let mut found = contents()?;
    found.retain(|binned| wanted.contains(&binned.path.to_lowercase()));
    Ok(found)
}

/// Obok każdego pliku `$RABC.txt` leży `$IABC.txt` z jego dawnym miejscem. Przeniesienie zabiera sam plik, więc opis
/// czegoś, czego w Koszu już nie ma, sprzątamy za Windows. To nie są dane człowieka.
pub fn forget(path: &str) {
    if let Some(note) = note(path).filter(|_| !path::exists(path)) {
        let _ = fs::remove_file(path::raw(&note));
    }
}

fn note(path: &str) -> Option<String> {
    let rest = path::last(path).strip_prefix("$R").filter(|_| path::in_bin(path))?;
    Some(path::join(&path::parent(path)?, &format!("$I{rest}")))
}

pub fn shell_item(binned: &Binned) -> Result<IShellItem> {
    binned.item.cast()
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::temp::Temp;
    use std::{fs::OpenOptions, os::windows::{fs::OpenOptionsExt, io::AsRawHandle}, process::Command};
    use windows::Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT},
        System::{Ioctl::{FSCTL_DELETE_REPARSE_POINT, FSCTL_SET_REPARSE_POINT}, IO::DeviceIoControl},
    };

    /// Znacznik jak na folderach OneDrive: punkt specjalny, ale nie dowiązanie. Własny, więc żaden program go nie obsłuży.
    fn mark(folder: &str, on: bool) {
        let data: &[u8] = if on { b"test" } else { b"" };
        let mut block = 0x1000_0042_u32.to_le_bytes().to_vec();
        block.extend([data.len() as u8, 0, 0, 0]);
        block.extend([7; 16]);
        block.extend(data);
        let file = OpenOptions::new().write(true).custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0).open(path::raw(folder)).unwrap();
        let (code, mut count) = (if on { FSCTL_SET_REPARSE_POINT } else { FSCTL_DELETE_REPARSE_POINT }, 0);
        unsafe { DeviceIoControl(HANDLE(file.as_raw_handle()), code, Some(block.as_ptr() as _), block.len() as u32, None, 0, Some(&mut count), None) }.unwrap();
    }

    #[test]
    fn cloud_folders_count_and_links_do_not() {
        let temp = Temp::new("chmura");
        let cloud = temp.folder(r"a\chmura");
        temp.file(r"a\chmura\duży.bin", &"x".repeat(100_000));
        temp.file(r"obok\duży.bin", &"x".repeat(500_000));
        assert!(Command::new("cmd").args(["/c", "mklink", "/J", &temp.at(r"a\łącze"), &temp.at("obok")]).output().unwrap().status.success());
        mark(&cloud, true);
        let special = fs::symlink_metadata(path::raw(&cloud)).unwrap().file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0;
        let (inside, whole, link) = (weight(&cloud).unwrap().0, weight(&temp.at("a")).unwrap().0, weight(&temp.at(r"a\łącze")).unwrap().0);
        mark(&cloud, false);
        assert!(special && inside >= 100_000, "{inside}");
        assert!((100_000..200_000).contains(&whole), "{whole}");
        assert!(link < 100_000, "{link}");
    }

    #[test]
    fn too_big_for_the_bin_is_refused() {
        let volume = Volume::of(&std::env::temp_dir().to_string_lossy()).unwrap();
        assert!(volume.id.starts_with('{') && volume.id.ends_with('}'));
        assert_eq!(volume.refuses(MEGABYTE / 2), None);
        let why = volume.refuses(u64::MAX / 2).unwrap();
        assert!(why.contains("Nic nie zostało usunięte"));
        // Folder w sieci nie ma Kosza; ta ścieżka nie istnieje, więc nikt nie czeka na odpowiedź.
        assert!(refuses(&[r"\\?\nic\a".into()]).unwrap().contains("nie ma Kosza"));
    }

    #[test]
    fn weight_covers_everything_inside() {
        let temp = Temp::new("waga");
        temp.file(r"a\b\duży.bin", &"x".repeat(100_000));
        temp.file(r"a\mały.txt", "x");
        let (size, longest) = weight(&temp.at("a")).unwrap();
        assert!((100_000..150_000).contains(&size));
        assert_eq!(longest, temp.at(r"a\b\duży.bin").encode_utf16().count());
        assert_eq!(weight(&temp.at("nie ma")).unwrap().0, 0);
    }

    #[test]
    fn too_long_for_the_bin_is_refused() {
        let temp = Temp::new("długość");
        temp.file(&format!(r"a\{}\{}\b.txt", "x".repeat(120), "ż".repeat(120)), "");
        assert!(refuses(&[temp.at("a")]).unwrap().contains("za długie"));
        assert_eq!(refuses(&[temp.file("c.txt", "")]), None);
    }

    #[test]
    fn only_notes_of_the_bin_are_forgotten() {
        assert_eq!(note(r"C:\$Recycle.Bin\S-1\$RABC.txt").as_deref(), Some(r"C:\$Recycle.Bin\S-1\$IABC.txt"));
        assert_eq!((note(r"C:\$Recycle.Bin\S-1\ABC.txt"), note(r"C:\folder\$RABC.txt")), (None, None));
    }

    #[test]
    fn sizes_read_like_in_windows() {
        assert_eq!((amount(4 * MEGABYTE), amount(4 * MEGABYTE + 1), amount(97388 * MEGABYTE)), ("4 MB".into(), "5 MB".into(), "96 GB".into()));
    }

    #[test]
    fn folder_nobody_can_look_into_is_not_weighed() {
        let temp = Temp::new("zamknięty");
        let shut = temp.folder(r"a\zamknięty");
        temp.file(r"a\zamknięty\duży.bin", "x");
        let rights = |change: &[&str]| assert!(Command::new("icacls").arg(&shut).args(change).output().unwrap().status.success());
        rights(&["/deny", "*S-1-1-0:(RD)"]);
        let (weight, why) = (weight(&temp.at("a")), refuses(&[temp.at("a")]));
        rights(&["/remove:d", "*S-1-1-0"]);
        assert_eq!(weight, None);
        assert!(why.unwrap().contains("Nie da się zajrzeć"));
        assert_eq!(refuses(&[temp.at("a")]), None);
    }
}
