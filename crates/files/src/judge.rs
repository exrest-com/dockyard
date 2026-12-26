//! Które miejsca na dysku asystent rusza od ręki, o które pyta, a których nie rusza wcale. Ścieżkę podaje model, więc
//! ocena dotyczy tego, dokąd naprawdę prowadzi, a nie tego, jak wygląda.

use crate::{path, places};
use std::{fs, iter, os::windows::fs::MetadataExt};
use windows::Win32::{
    Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM},
    UI::Shell::{
        FOLDERID_CommonStartup, FOLDERID_Documents, FOLDERID_LocalAppData, FOLDERID_LocalAppDataLow, FOLDERID_ProgramData, FOLDERID_ProgramFiles,
        FOLDERID_ProgramFilesX86, FOLDERID_RoamingAppData, FOLDERID_Startup, FOLDERID_Windows,
    },
};

/// Dowiązania, które prowadzą w kółko, kończą się po tylu skokach.
const JUMPS: usize = 40;

/// Dlaczego miejsca nie wolno ruszyć.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refusal {
    /// To nie jest ścieżka na dysku albo nie wiadomo, dokąd prowadzi.
    Unknown,
    Network,
    /// To, co tu leży, uruchamia się samo razem z Windows.
    Startup,
    /// Foldery Windows, programów i ich ustawień oraz Kosz.
    System,
    Hidden,
    /// Główny folder człowieka albo coś, w czym leży taki folder.
    Main,
}

/// Miejsce, które wolno ruszyć.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    /// Bez dowiązań i krótkich nazw po drodze. Dowiązanie na końcu zostaje sobą.
    pub path: String,
    /// Leży w folderach człowieka; o każde inne trzeba zapytać.
    pub own: bool,
    pub is: Is,
}

/// Co leży w tym miejscu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Is {
    Nothing,
    File,
    Folder,
}

/// Foldery człowieka i te zamknięte dla asystenta, już po rozwinięciu dowiązań.
#[derive(Clone, Debug, Default)]
pub struct Homes {
    /// Nazwa dla modelu (`downloads`) i ścieżka.
    own: Vec<(&'static str, String)>,
    startup: Vec<String>,
    system: Vec<String>,
}

impl Homes {
    /// Foldery tego komputera. Pulpit przeniesiony do sieci nie jest już miejscem, które ruszamy od ręki.
    pub fn read() -> Self {
        let real = |path: String| (!is_network(&path)).then(|| settled(&path));
        let known = |folders: &[&_]| -> Vec<String> { folders.iter().filter_map(|folder| places::known(folder)).filter_map(real).collect() };
        let shells = known(&[&FOLDERID_Documents]).into_iter().flat_map(|documents| shells(&documents));
        Homes {
            own: places::folders().into_iter().filter_map(|(id, _, folder)| Some((id, places::known(&folder).and_then(real)?))).collect(),
            startup: known(&[&FOLDERID_Startup, &FOLDERID_CommonStartup]).into_iter().chain(shells).collect(),
            system: known(&[
                &FOLDERID_Windows, &FOLDERID_ProgramFiles, &FOLDERID_ProgramFilesX86, &FOLDERID_ProgramData,
                &FOLDERID_RoamingAppData, &FOLDERID_LocalAppData, &FOLDERID_LocalAppDataLow,
            ]),
        }
    }

    /// Podane wprost, do prób na własnych folderach.
    #[doc(hidden)]
    pub fn of(own: Vec<(&'static str, String)>, startup: Vec<String>, system: Vec<String>) -> Self {
        Homes { own, startup, system }
    }

    pub fn own(&self) -> impl Iterator<Item = &str> {
        self.own.iter().map(|(_, path)| path.as_str())
    }

    /// Pełna ścieżka z tego, co podał model: `downloads/umowa.pdf` albo od razu pełnej.
    fn full(&self, given: &str) -> Option<String> {
        let given = given.trim().trim_matches('"');
        let (first, rest) = given.split_once(['/', '\\']).unwrap_or((given, ""));
        match self.own.iter().find(|(id, _)| id.eq_ignore_ascii_case(first)) {
            Some((_, home)) => path::normal(&path::join(home, rest)),
            None => path::normal(given),
        }
    }

    pub fn judge(&self, given: &str) -> Result<Spot, Refusal> {
        self.weigh(given).map(|(spot, _)| spot)
    }

    /// Ocena miejsca i to, dokąd naprawdę prowadzi, gdy jest dowiązaniem.
    fn weigh(&self, given: &str) -> Result<(Spot, String), Refusal> {
        let given = self.full(given).ok_or(Refusal::Unknown)?;
        // Samo spojrzenie na taką ścieżkę logowałoby się na cudzy serwer, więc to idzie przed wszystkim, co dotyka dysku.
        if is_network(&given) {
            return Err(Refusal::Network);
        }
        let place = match path::parent(&given) {
            Some(up) => path::join(&settled(&follow(&up)?), path::last(&given)),
            None => given.clone(),
        };
        // Dowiązanie trzeba ocenić dwa razy: tam, gdzie leży, i tam, dokąd prowadzi. Liczy się gorsze z obu.
        let goal = settled(&follow(&place)?);
        let place = path::long(&place);
        let own = self.verdict(&place, &is_odd)? & self.verdict(&goal, &is_odd)?;
        let is = match fs::metadata(path::raw(&place)) {
            Ok(about) if about.is_dir() => Is::Folder,
            Ok(_) => Is::File,
            Err(_) => Is::Nothing,
        };
        Ok((Spot { path: place, own, is }, goal))
    }

    /// Jak [`Homes::judge`], ale dla miejsca, w którym coś dopiero stanie. Zamknięte miejsce może jeszcze nie istnieć, więc
    /// folder pod jego nazwą albo ustawiony tak, że wypadłoby w środku, przyniósłby tam własną zawartość.
    pub fn judge_result(&self, given: &str) -> Result<Spot, Refusal> {
        let (spot, goal) = self.weigh(given)?;
        let holds = |folders: &[String]| folders.iter().any(|folder| path::inside(folder, &spot.path) || path::inside(folder, &goal));
        match () {
            _ if holds(&self.startup) => Err(Refusal::Startup),
            _ if holds(&self.system) => Err(Refusal::System),
            _ => Ok(spot),
        }
    }

    /// Jak [`Homes::judge`], ale dla czegoś, co ma stąd zniknąć albo zmienić nazwę.
    pub fn judge_moved(&self, given: &str) -> Result<Spot, Refusal> {
        let spot = self.judge(given)?;
        let mut all = self.own().chain(self.closed());
        if path::is_root(&spot.path) || all.any(|main| path::inside(main, &spot.path)) { Err(Refusal::Main) } else { Ok(spot) }
    }

    /// Jak [`Homes::judge`], ale dla czegoś, co ma zostać skopiowane razem z zawartością.
    pub fn judge_copied(&self, given: &str) -> Result<Spot, Refusal> {
        let (spot, goal) = self.weigh(given)?;
        // Kopia dowiązania zabiera zawartość folderu, do którego ono prowadzi.
        let whole = |path: &str| path::is_root(path) || self.closed().any(|closed| path::inside(closed, path));
        if whole(&spot.path) || whole(&goal) { Err(Refusal::Main) } else { Ok(spot) }
    }

    fn closed(&self) -> impl Iterator<Item = &str> {
        self.startup.iter().chain(&self.system).map(String::as_str)
    }

    /// Czy miejsce leży w folderach człowieka. `odd` mówi, czy wpis jest ukryty albo systemowy.
    fn verdict(&self, real: &str, odd: &dyn Fn(&str) -> bool) -> Result<bool, Refusal> {
        let within = |folders: &[String]| folders.iter().any(|folder| path::inside(real, folder));
        if is_network(real) {
            return Err(Refusal::Network);
        }
        if within(&self.startup) {
            return Err(Refusal::Startup);
        }
        if within(&self.system) || path::in_bin(real) {
            return Err(Refusal::System);
        }
        let home = self.own().filter(|home| path::inside(real, home)).max_by_key(|home| home.len());
        // Dyski same są dla Windows ukryte i systemowe, więc patrzymy dopiero na to, co leży niżej.
        let top = home.unwrap_or(path::root(real));
        let mut steps = iter::successors(Some(real.to_owned()), |at| path::parent(at)).take_while(|at| at.len() > top.len());
        if steps.any(|at| odd(&at)) { Err(Refusal::Hidden) } else { Ok(home.is_some()) }
    }
}

/// Skrypty z tych folderów PowerShell uruchamia przy każdym otwarciu, więc to też autostart. Kto trzyma ustawienia
/// w jednym miejscu, ma tu dowiązania, więc zamknięte jest i dowiązanie, i to, do czego prowadzi.
fn shells(documents: &str) -> Vec<String> {
    let scripts = ["", "profile.ps1", "Microsoft.PowerShell_profile.ps1", "Microsoft.PowerShellISE_profile.ps1", "Microsoft.VSCode_profile.ps1"];
    let folders = ["PowerShell", "WindowsPowerShell"].map(|name| path::join(documents, name));
    let all = folders.iter().flat_map(|folder| scripts.map(|script| if script.is_empty() { folder.clone() } else { path::join(folder, script) }));
    all.flat_map(|place| {
        let goal = follow(&place).ok().map(|goal| settled(&goal));
        iter::once(place).chain(goal)
    })
    .collect()
}

/// Pierwsza rzecz, której nazwa jest już zajęta w tym folderze, albo dwie o tej samej nazwie. Windows zapytałby wtedy
/// człowieka o zamianę, a asystent niczego nie zastępuje.
pub fn clash(paths: &[String], to: &str) -> Option<String> {
    let mut names: Vec<String> = Vec::new();
    paths.iter().map(|path| (path, path::last(path))).find_map(|(path, name)| {
        let here = path::parent(path).is_some_and(|up| path::same(&up, to));
        let twice = names.contains(&name.to_lowercase());
        names.push(name.to_lowercase());
        (!here && (twice || path::exists(&path::join(to, name)))).then(|| name.to_owned())
    })
}

fn is_network(path: &str) -> bool {
    path::drive_kind(path) == path::NETWORK
}

fn is_odd(path: &str) -> bool {
    let odd = (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM).0;
    fs::symlink_metadata(path::raw(path)).is_ok_and(|about| about.file_attributes() & odd != 0)
}

/// Droga po rozwinięciu wszystkich dowiązań. Idziemy po jednym folderze, bo dowiązanie do sieci trzeba poznać, zanim
/// Windows pójdzie za nim sam.
fn follow(path: &str) -> Result<String, Refusal> {
    let parts = |path: &str| -> Vec<String> {
        let rest = path.strip_prefix(path::root(path)).unwrap_or_default();
        rest.split('\\').rev().filter(|part| !part.is_empty()).map(str::to_owned).collect()
    };
    let (mut at, mut left, mut jumps) = (path::root(path).to_owned(), parts(path), 0);
    while let Some(part) = left.pop() {
        let next = path::join(&at, &part);
        if !fs::symlink_metadata(path::raw(&next)).is_ok_and(|about| about.file_type().is_symlink()) {
            at = next;
            continue;
        }
        jumps += 1;
        let goal = fs::read_link(path::raw(&next)).map_err(|_| Refusal::Unknown)?;
        let goal = goal.to_string_lossy();
        // Dowiązanie bywa zapisane względem folderu, w którym leży, albo dysku.
        let goal = match goal.as_bytes() {
            [b'\\', b'\\', ..] | [_, b':', ..] => path::normal(&goal),
            [b'\\', ..] => path::normal(&path::join(path::root(&at), &goal)),
            _ => path::normal(&path::join(&at, &goal)),
        };
        let goal = goal.filter(|_| jumps <= JUMPS).ok_or(Refusal::Unknown)?;
        if is_network(&goal) {
            return Err(Refusal::Network);
        }
        at = path::root(&goal).to_owned();
        left.extend(parts(&goal));
    }
    Ok(at)
}

/// Bez liter z `subst` i krótkich nazw. Czego jeszcze nie ma na dysku, dopisujemy do tego, co już jest.
fn settled(path: &str) -> String {
    match path::parent(path).filter(|_| !path::exists(path)) {
        Some(up) => path::join(&settled(&up), path::last(path)),
        None => path::real(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temp::Temp;
    use std::process::Command;

    fn homes(own: &str, startup: &str, system: &str) -> Homes {
        Homes::of(vec![("documents", own.into())], vec![startup.into()], vec![system.into()])
    }

    fn made_up() -> Homes {
        homes(r"C:\Users\Jan\Documents", r"C:\Users\Jan\Documents\start", r"C:\Windows")
    }

    #[test]
    fn verdict_depends_on_where_it_lies() {
        let homes = made_up();
        let hidden = |path: &str| path.ends_with(r"\.ukryty") || path == r"C:\Users\Jan\Documents";
        let verdict = |path: &str| homes.verdict(path, &hidden);
        assert_eq!(verdict(r"C:\Users\Jan\Documents\a.pdf"), Ok(true), "sam główny folder może mieć dowolne cechy");
        assert_eq!(verdict(r"c:\users\JAN\documents\Praca\a.pdf"), Ok(true));
        assert_eq!(verdict(r"C:\Users\Jan\Documents"), Ok(true));
        assert_eq!(verdict(r"C:\Users\Jan\Documents 2\a.pdf"), Ok(false));
        assert_eq!(verdict(r"C:\dane"), Ok(false));
        assert_eq!(verdict(r"C:\"), Ok(false));
        assert_eq!(verdict(r"C:\Windows"), Err(Refusal::System));
        assert_eq!(verdict(r"C:\WINDOWS\System32\a.dll"), Err(Refusal::System));
        assert_eq!(verdict(r"C:\Users\Jan\Documents\start\a.lnk"), Err(Refusal::Startup));
        assert_eq!(verdict(r"C:\$Recycle.Bin\S-1\$RA.txt"), Err(Refusal::System));
        assert_eq!(verdict(r"C:\Users\Jan\Documents\.ukryty"), Err(Refusal::Hidden));
        assert_eq!(verdict(r"C:\Users\Jan\Documents\.ukryty\a\b.txt"), Err(Refusal::Hidden));
        assert_eq!(verdict(r"C:\dane\.ukryty\b.txt"), Err(Refusal::Hidden));
        assert_eq!(verdict(r"\\nas\foto\a"), Err(Refusal::Network));
    }

    #[test]
    fn names_of_folders_become_paths() {
        let homes = made_up();
        for (given, full) in [
            ("documents/umowa.pdf", r"C:\Users\Jan\Documents\umowa.pdf"),
            (r"Documents\a\b", r"C:\Users\Jan\Documents\a\b"),
            ("documents", r"C:\Users\Jan\Documents"),
            (r#" "C:\dane\a.txt" "#, r"C:\dane\a.txt"),
            ("documents/../../../Windows/a", r"C:\Windows\a"),
        ] {
            assert_eq!(homes.full(given).as_deref(), Some(full), "{given}");
        }
        for wrong in ["", "umowa.pdf", "pictures/a", r"\a", "shell:startup", r"documents\a.txt:ukryty", r"\\.\C:\a"] {
            assert_eq!(homes.judge(wrong), Err(Refusal::Unknown), "{wrong}");
        }
        // Przed zajrzeniem na dysk, bo samo pytanie logowałoby się na serwer.
        assert_eq!(homes.judge(r"\\serwer\udział\a.pdf"), Err(Refusal::Network));
        assert_eq!(homes.judge("//serwer/udział/a.pdf"), Err(Refusal::Network));
        assert_eq!(homes.judge(r"\\?\UNC\serwer\udział\a.pdf"), Err(Refusal::Network));
    }

    #[test]
    fn linked_folder_of_a_shell_is_closed_on_both_ends() {
        let temp = Temp::in_sight("powłoka");
        let own = temp.folder("moje");
        temp.file(r"moje\ustawienia\ps\a.txt", "");
        temp.file(r"moje\ustawienia\b.txt", "");
        let made = Command::new("cmd").args(["/c", "mklink", "/J", &temp.at(r"moje\PowerShell"), &temp.at(r"moje\ustawienia\ps")]).output().unwrap();
        assert!(made.status.success());
        let homes = Homes::of(vec![("documents", own.clone())], shells(&own), vec![]);
        for place in ["PowerShell", "powershell/profile.ps1", "PowerShell/nowy/x.ps1", "ustawienia/ps", "ustawienia/ps/profile.ps1", "WindowsPowerShell", "WindowsPowerShell/profile.ps1"] {
            assert_eq!(homes.judge(&format!("documents/{place}")), Err(Refusal::Startup), "{place}");
            assert_eq!(homes.judge_result(&format!("documents/{place}")), Err(Refusal::Startup), "{place}");
        }
        assert_eq!(homes.judge_moved("documents/ustawienia"), Err(Refusal::Main), "z nim przeniósłby się i ten folder");
        assert_eq!(homes.judge_result("documents/ustawienia/c.txt").map(|spot| spot.own), Ok(true));
    }

    #[test]
    fn way_around_does_not_help() {
        let temp = Temp::in_sight("sąd");
        let own = temp.folder("moje");
        temp.file(r"moje\a.txt", "");
        temp.file(r"moje\start\b.lnk", "");
        temp.file(r"system\c.dll", "");
        temp.file(r"moje\ukryty\d.txt", "");
        assert!(Command::new("attrib").args(["+h", &temp.at(r"moje\ukryty")]).status().unwrap().success());
        let link = |from: &str, to: &str| {
            let made = Command::new("cmd").args(["/c", "mklink", "/J", &temp.at(from), &temp.at(to)]).output().unwrap();
            assert!(made.status.success());
        };
        link(r"moje\do systemu", "system");
        link(r"moje\do siebie", "moje");
        link(r"moje\do ukrytego", r"moje\ukryty");
        link("z zewnątrz", "moje");
        link(r"moje\do wszystkiego", "");
        link(r"moje\pętla", r"moje\pętla 2");
        link(r"moje\pętla 2", r"moje\pętla");
        let homes = homes(&own, &temp.at(r"moje\start"), &temp.at("system"));
        let judge = |name: &str| homes.judge(&format!("documents/{name}"));

        assert_eq!(judge("a.txt"), Ok(Spot { path: temp.at(r"moje\a.txt"), own: true, is: Is::File }));
        assert_eq!(judge(r"nowy\plik.txt"), Ok(Spot { path: temp.at(r"moje\nowy\plik.txt"), own: true, is: Is::Nothing }), "tego jeszcze nie ma");
        assert_eq!(judge("../system/c.dll"), Err(Refusal::System));
        assert_eq!(judge("do systemu/c.dll"), Err(Refusal::System));
        assert_eq!(judge("do systemu/nowy.dll"), Err(Refusal::System));
        assert_eq!(judge("do systemu"), Err(Refusal::System), "samo dowiązanie też");
        assert_eq!(judge("start/x.lnk"), Err(Refusal::Startup));
        assert_eq!(judge("ukryty/d.txt"), Err(Refusal::Hidden));
        assert_eq!(judge("do ukrytego/d.txt"), Err(Refusal::Hidden));
        assert_eq!(judge("pętla/a.txt"), Err(Refusal::Unknown));
        // Droga okrężna do własnego pliku kończy się prawdziwą ścieżką.
        assert_eq!(judge("do siebie/a.txt"), judge("a.txt"));
        assert_eq!(homes.judge(&temp.at(r"z zewnątrz\a.txt")), judge("a.txt"));

        assert_eq!(homes.judge_moved("documents/a.txt").map(|spot| spot.own), Ok(true));
        assert_eq!(homes.judge_moved("documents"), Err(Refusal::Main));
        assert_eq!(homes.judge_copied("documents"), Err(Refusal::Main), "w środku jest folder zamknięty");
        assert_eq!(homes.judge_moved(r"C:\"), Err(Refusal::Main));
        assert_eq!(homes.judge_copied(r"C:\"), Err(Refusal::Main));
        assert_eq!(homes.judge_copied("documents/do wszystkiego"), Err(Refusal::Main), "kopia zabrałaby zawartość");
    }

    /// Żadnego z tych zamkniętych folderów jeszcze nie ma. Właśnie wtedy dałoby się coś podstawić pod ich nazwę.
    #[test]
    fn nothing_is_put_where_a_closed_place_would_be() {
        let temp = Temp::in_sight("wynik");
        let own = temp.folder("moje");
        temp.folder("obce");
        let homes = homes(&own, &temp.at(r"moje\PowerShell"), &temp.at(r"obce\a\b\programy"));
        let judge = |path: &str| homes.judge_result(path).map(|spot| (spot.path, spot.own, spot.is));
        for name in ["PowerShell", "powershell", "POWERSHELL", r"PowerShell\Modules", r"nowy\..\PowerShell"] {
            assert_eq!(judge(&format!("documents/{name}")), Err(Refusal::Startup), "{name}");
            assert_eq!(homes.judge(&format!("documents/{name}")), Err(Refusal::Startup), "{name}");
        }
        assert_eq!(judge("documents/PowerShell 7"), Ok((temp.at(r"moje\PowerShell 7"), true, Is::Nothing)));
        // Zamknięte miejsce wypadłoby w środku.
        assert_eq!(judge(&temp.at(r"obce\a")), Err(Refusal::System));
        assert_eq!(judge(&temp.at(r"obce\A\b")), Err(Refusal::System));
        assert_eq!(judge(&temp.at("moje")), Err(Refusal::Startup));
        assert_eq!(judge(&temp.at(r"obce\c")), Ok((temp.at(r"obce\c"), false, Is::Nothing)));
    }

    #[test]
    fn taken_names_are_noticed() {
        let temp = Temp::in_sight("zajęte");
        let (a, b) = (temp.file(r"skąd\a.txt", ""), temp.file(r"skąd\b.txt", ""));
        let (to, other) = (temp.folder("dokąd"), temp.file(r"inny\A.TXT", ""));
        temp.file(r"dokąd\B.txt", "");
        assert_eq!(clash(slice(&a), &to), None);
        assert_eq!(clash(&[a.clone(), b.clone()], &to).as_deref(), Some("b.txt"));
        assert_eq!(clash(&[a.clone(), other], &to).as_deref(), Some("A.TXT"));
        assert_eq!(clash(slice(&b), &temp.at("skąd")), None, "kopia obok siebie dostaje własną nazwę");
    }

    fn slice(one: &String) -> &[String] {
        std::slice::from_ref(one)
    }

    #[test]
    fn folders_of_this_computer() {
        let homes = Homes::read();
        assert!(homes.own().count() > 0 && !homes.startup.is_empty() && homes.system.len() >= 5, "{homes:?}");
        assert_eq!(homes.judge(r"C:\Windows\notepad.exe"), Err(Refusal::System));
        assert_eq!(homes.judge(&homes.startup[0]), Err(Refusal::Startup));
        assert_eq!(homes.judge(&path::join(&homes.startup[0], "nowy.lnk")), Err(Refusal::Startup));
        assert_eq!(homes.judge("documents/PowerShell/profile.ps1"), Err(Refusal::Startup));
        for home in homes.own() {
            assert_eq!(homes.judge(home), Ok(Spot { path: home.to_owned(), own: true, is: Is::Folder }));
            assert_eq!(homes.judge_moved(home), Err(Refusal::Main));
        }
    }
}
