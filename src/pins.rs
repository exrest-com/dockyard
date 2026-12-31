//! Pozycje na półce i to, które otwarte programy każda z nich oznacza. Skrót z pulpitu i okno tego samego programu
//! mają różne adresy, a w doku mają być jedną ikoną.

use crate::{config::{Config, Item, Store}, launchpad, own, shell::{Com, APPS_FOLDER}, taskbar::{Group, Taskbar}};
use serde::Serialize;
use std::{collections::HashMap, ffi::c_void, sync::Mutex, thread};
use crate::events::Emitter;
use tauri::{AppHandle, Manager};
use windows::{
    core::{HSTRING, PWSTR},
    Win32::{
        Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_Link_Arguments, PKEY_Link_TargetParsingPath},
        System::Com::CoTaskMemFree,
        UI::Shell::{IShellItem2, SHCreateItemFromParsingName},
    },
};

#[derive(Clone, Serialize)]
pub struct Pin {
    #[serde(flatten)]
    item: Item,
    /// Małymi literami adresy grup, które ta pozycja zastępuje. `\*\` w adresie to dowolny folder z numerem wersji.
    /// Te adresy czyta też `face::dock`.
    also: Vec<String>,
}

impl Pin {
    fn stands_for(&self, group: &str) -> bool {
        self.item.target.to_lowercase() == group || self.also.iter().any(|address| fits(address, group))
    }
}

/// Discord i inne programy same się aktualizują do folderu obok, na przykład `app-1.0.9`, a skrót prowadzi piętro wyżej.
const ANY_VERSION: &str = r"\*\";

fn fits(address: &str, group: &str) -> bool {
    let Some((folder, file)) = address.split_once(ANY_VERSION) else { return address == group };
    let between = || group.strip_prefix(folder)?.strip_prefix('\\')?.strip_suffix(file)?.strip_suffix('\\');
    between().is_some_and(|name| !name.contains('\\') && name.as_bytes().windows(3).any(|w| w[0].is_ascii_digit() && w[1] == b'.' && w[2].is_ascii_digit()))
}

/// Separator to pozycja jak każda inna, tylko nie prowadzi do żadnego programu. Po tym początku adresu stoi numer.
pub const GAP: &str = "dockyard:gap:";

pub fn is_gap(target: &str) -> bool {
    target.starts_with(GAP)
}

/// Miejsce dla separatora, którego nikt nie wskazał: ostatnie między dwiema ikonami. Na samym końcu półki i tak stoi stała kreska
/// przed programami albo Koszem, więc byłyby dwie obok siebie.
fn between_icons(config: &Config) -> Option<usize> {
    let seen: Vec<_> = config.items.iter().enumerate().filter(|(_, item)| is_seen(config, item)).collect();
    seen.windows(2).rev().find(|pair| pair.iter().all(|(_, item)| !is_gap(&item.target))).map(|pair| pair[1].0)
}

/// Stawia nowy separator za pozycją `after`, a gdy takiej nie ma, między ostatnimi ikonami.
pub fn add_gap(config: &mut Config, after: Option<&str>) {
    let last = config.items.iter().filter_map(|item| item.target.strip_prefix(GAP)?.parse::<u32>().ok()).max();
    let gap = Item { name: "Separator".into(), target: format!("{GAP}{}", last.map_or(1, |last| last.saturating_add(1))) };
    let place = config.items.iter().position(|item| Some(item.target.as_str()) == after).map(|place| place + 1);
    let place = place.or_else(|| between_icons(config)).unwrap_or(config.items.len());
    config.items.insert(place, gap);
}

/// Pełna kolejność z podanej bez separatorów, na przykład przez asystenta: one zostają na swoich miejscach.
pub fn around_gaps(config: &Config, targets: &[String]) -> Vec<String> {
    let seen = || config.items.iter().filter(|item| is_seen(config, item)).map(|item| item.target.clone());
    let mut programs: Vec<String> = seen().filter(|target| !is_gap(target)).collect();
    programs.sort_by_key(|own| targets.iter().position(|target| target == own).unwrap_or(targets.len()));
    let mut programs = programs.into_iter();
    seen().filter_map(|target| if is_gap(&target) { Some(target) } else { programs.next() }).collect()
}

/// Już ustalone: adres pozycji → adresy grup.
#[derive(Default)]
pub struct Pins(Mutex<HashMap<String, Vec<String>>>);

/// Czy pozycję teraz widać. Launchpad jest tylko w niektórych stylach, ale jego miejsce na półce czeka.
fn is_seen(config: &Config, item: &Item) -> bool {
    item.target != launchpad::TARGET || launchpad::shown(config)
}

pub fn targets(app: &AppHandle) -> Vec<String> {
    app.state::<Store>().peek(|config| config.items.iter().filter(|item| is_seen(config, item)).map(|item| item.target.clone()).collect())
}

/// Które miejsce na całej liście odpowiada `index` wśród widocznych pozycji.
pub fn place(config: &Config, index: usize) -> usize {
    let mut seen = config.items.iter().enumerate().filter(|(_, item)| is_seen(config, item));
    seen.nth(index).map_or(config.items.len(), |(place, _)| place)
}

/// Ustawia pozycje w kolejności `targets`, a niewymienione za nimi. Te, których nie widać, zostają na swoich miejscach.
pub fn arrange(config: &mut Config, targets: &[String]) {
    let seen: Vec<bool> = config.items.iter().map(|item| is_seen(config, item)).collect();
    let mut wanted: Vec<Item> = config.items.iter().cloned().zip(seen.clone()).filter_map(|(item, seen)| seen.then_some(item)).collect();
    wanted.sort_by_key(|item| targets.iter().position(|target| *target == item.target).unwrap_or(targets.len()));
    let places = config.items.iter_mut().zip(seen).filter_map(|(item, seen)| seen.then_some(item));
    places.zip(wanted).for_each(|(place, item)| *place = item);
}

/// Lista na półkę. Czego jeszcze nie wiadomo, ustala się w tle i dociera następnym zdarzeniem.
pub fn list(app: &AppHandle) -> Vec<Pin> {
    let items = app.state::<Store>().peek(|config| config.items.iter().filter(|item| is_seen(config, item)).cloned().collect::<Vec<_>>());
    let pins = app.state::<Pins>();
    let mut known = pins.0.lock().unwrap();
    let new: Vec<String> = items.iter().map(|item| item.target.clone()).filter(|target| !known.contains_key(target)).collect();
    known.extend(new.iter().map(|target| (target.clone(), Vec::new())));
    if !new.is_empty() {
        let app = app.clone();
        thread::spawn(move || learn(app, new));
    }
    // Nazwa naszego okna zależy od języka, a w pliku została taka, jaka była przy dodaniu.
    let named = |item: Item| own::named(&item.target).map_or(item, |own| own.item());
    items.into_iter().map(named).map(|item| Pin { also: known.get(&item.target).cloned().unwrap_or_default(), item }).collect()
}

fn learn(app: AppHandle, targets: Vec<String>) {
    let _com = Com::new();
    let found: Vec<_> = targets.into_iter().map(|target| (groups_of(&target), target)).filter(|(also, _)| !also.is_empty()).collect();
    if !found.is_empty() {
        app.state::<Pins>().0.lock().unwrap().extend(found.into_iter().map(|(also, target)| (target, also)));
        let _ = app.emit("items", list(&app));
    }
}

pub fn publish(app: &AppHandle, config: Config) {
    let kept = |target: &String| config.items.iter().any(|item| item.target == *target);
    app.state::<Pins>().0.lock().unwrap().retain(|target, _| kept(target)); // pod tą ścieżką może się pojawić co innego
    let _ = app.emit("items", list(app));
}

/// Działający program, do którego prowadzi ten adres. Na pasku bywa pod ścieżką swojego pliku, a nie pod adresem z menu Start.
pub fn running(app: &AppHandle, target: &str) -> Option<Group> {
    let _com = Com::new();
    let (own, also) = (target.to_lowercase(), groups_of(target));
    let groups = app.state::<Taskbar>().groups.lock().unwrap().clone();
    groups.into_iter().find(|group| group.target.to_lowercase() == own || also.iter().any(|address| fits(address, &group.target.to_lowercase())))
}

/// Pozycja, pod którą stoi ta grupa okien.
pub fn standing_for(app: &AppHandle, group: &str) -> Option<Item> {
    let wanted = group.to_lowercase();
    list(app).into_iter().find(|pin| pin.stands_for(&wanted)).map(|pin| pin.item)
}

/// Program, do którego prowadzi skrót albo wpis z menu Start: jego plik i identyfikator. Skrót z argumentami otwiera
/// coś konkretnego, na przykład folder w Eksploratorze, więc sam plik programu to za mało, żeby stał za każdym jego oknem.
fn groups_of(target: &str) -> Vec<String> {
    // Dysk sieciowy, który nie odpowiada, zatrzymałby resztę, a nasze własne okna nie są plikami.
    if target.starts_with(r"\\") || target.starts_with("dockyard:") {
        return Vec::new();
    }
    let read = || unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(target), None).ok()?;
        let arguments = item.GetString(&PKEY_Link_Arguments).ok().map(take).unwrap_or_default();
        let path = item.GetString(&PKEY_Link_TargetParsingPath).ok().map(take).and_then(|path| program(&path, &arguments));
        let id = item.GetString(&PKEY_AppUserModel_ID).ok().map(take).filter(|id| !id.is_empty());
        Some([path, id.map(|id| format!("{APPS_FOLDER}\\{id}"))])
    };
    let own = target.to_lowercase();
    let mut found: Vec<String> = read().into_iter().flatten().flatten().map(|group| group.to_lowercase()).collect();
    let versions = [&own].into_iter().chain(&found).find_map(|path| in_versions(path));
    found.extend(versions);
    found.retain(|group| !group.is_empty() && *group != own);
    found
}

/// Ten sam plik programu, ale w folderze z numerem wersji.
fn in_versions(path: &str) -> Option<String> {
    let (folder, file) = path.rsplit_once('\\')?;
    (file.ends_with(".exe") && !path.starts_with("shell:")).then(|| format!("{folder}{ANY_VERSION}{file}"))
}

/// Plik programu, który otwiera skrót, albo nic, gdy argumenty wybierają w nim coś konkretnego. Nie wybierają niczego:
/// ślad po miejscu skrótu (Brave) i nazwa programu dla Squirrela, który go uruchamia (Discord).
fn program(path: &str, arguments: &str) -> Option<String> {
    let mut path = path.to_owned();
    let mut words = arguments.split('"').enumerate().flat_map(|(i, part)| if i % 2 == 1 { vec![part] } else { part.split_whitespace().collect() });
    while let Some(word) = words.next() {
        let word = word.to_lowercase();
        if word == "--processstart" {
            let (folder, file) = (path.rsplit_once('\\')?.0, words.next()?.rsplit('\\').next()?);
            path = format!("{folder}\\{file}");
        } else if !word.starts_with("--source-shortcut-location=") {
            return None;
        }
    }
    Some(path)
}

fn take(raw: PWSTR) -> String {
    unsafe {
        let text = String::from_utf16_lossy(raw.as_wide());
        CoTaskMemFree(Some(raw.0 as *const c_void));
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(targets: &[&str]) -> Vec<Item> {
        targets.iter().map(|target| Item { name: String::new(), target: target.to_string() }).collect()
    }

    #[test]
    fn hidden_launchpad_keeps_its_place_on_the_shelf() {
        let mut config = Config { items: items(&["a", launchpad::TARGET, "b", "c"]), ..Config::default() };
        assert_eq!([0, 1, 2, 3].map(|index| place(&config, index)), [0, 2, 3, 4]);
        let mut order = |targets: &[&str]| {
            arrange(&mut config, &targets.iter().map(|target| target.to_string()).collect::<Vec<_>>());
            config.items.iter().map(|item| item.target.clone()).collect::<Vec<_>>()
        };
        assert_eq!(order(&["c", "a", "b"]), ["c", launchpad::TARGET, "a", "b"]);
        assert_eq!(order(&["b"]), ["b", launchpad::TARGET, "c", "a"]); // asystent podaje czasem tylko jedną nazwę
    }

    #[test]
    fn separators_are_added_where_asked_and_never_twice_the_same() {
        let mut config = Config { items: items(&["a", "b", "c"]), ..Config::default() };
        let mut add = |after: Option<&str>| {
            add_gap(&mut config, after);
            config.items.iter().map(|item| item.target.strip_prefix(GAP).unwrap_or(&item.target).to_owned()).collect::<Vec<_>>()
        };
        assert_eq!(add(None), ["a", "b", "1", "c"]);
        assert_eq!(add(Some("a")), ["a", "2", "b", "1", "c"]);
        assert_eq!(add(Some("nie ma")), ["a", "2", "b", "1", "c", "3"]); // wolnego miejsca między ikonami już nie ma
        config.items.retain(|item| item.target != "dockyard:gap:2");
        add_gap(&mut config, Some(""));
        let targets: Vec<_> = config.items.iter().map(|item| item.target.as_str()).collect();
        assert_eq!(targets, ["a", "dockyard:gap:4", "b", "dockyard:gap:1", "c", "dockyard:gap:3"]);
    }

    #[test]
    fn separators_stand_still_when_only_programs_are_ordered() {
        let config = Config { items: items(&["a", "dockyard:gap:1", launchpad::TARGET, "b", "c", "dockyard:gap:2"]), ..Config::default() };
        let order = |targets: &[&str]| around_gaps(&config, &targets.iter().map(|target| target.to_string()).collect::<Vec<_>>());
        assert_eq!(order(&["c", "b"]), ["c", "dockyard:gap:1", "b", "a", "dockyard:gap:2"]);
        let mut config = config.clone();
        arrange(&mut config, &order(&["c", "b"]));
        let targets: Vec<_> = config.items.iter().map(|item| item.target.as_str()).collect();
        assert_eq!(targets, ["c", "dockyard:gap:1", launchpad::TARGET, "b", "a", "dockyard:gap:2"]);
    }

    #[test]
    fn a_separator_stands_for_no_program() {
        let pin = Pin { item: items(&["dockyard:gap:1"]).remove(0), also: groups_of("dockyard:gap:1") };
        assert!(pin.also.is_empty() && !pin.stands_for("dockyard:files") && !pin.stands_for(r"c:\a.exe"));
    }

    #[test]
    fn harmless_arguments_do_not_hide_the_program() {
        let discord = Some(r"C:\Apps\Discord\Discord.exe".to_owned());
        assert_eq!(program(r"C:\b\brave.exe", "--source-shortcut-location=desktop").as_deref(), Some(r"C:\b\brave.exe"));
        assert_eq!(program(r"C:\Apps\Discord\Discord.exe", "--processStart Discord.exe"), discord);
        assert_eq!(program(r"C:\Apps\Discord\Update.exe", r#"--processStart "Discord.exe""#), discord);
        assert_eq!(program(r"C:\b\brave.exe", "  ").as_deref(), Some(r"C:\b\brave.exe"));
        // Te otwierają coś konkretnego: folder, profil, stronę zapisaną jako program.
        for aimed in [r"C:\Zdjęcia", "--profile-directory=Praca", "--source-shortcut-location=desktop --app-id=abc", "--processStart", r#"--processStart a.exe --process-start-args "--x""#] {
            assert_eq!(program(r"C:\b\brave.exe", aimed), None, "{aimed}");
        }
    }

    #[test]
    fn shortcut_stands_for_every_version_of_its_program() {
        let address = in_versions(r"c:\apps\discord\discord.exe").unwrap();
        for right in [r"c:\apps\discord\app-1.0.9\discord.exe", r"c:\apps\discord\phoenix-2.0.102209\discord.exe"] {
            assert!(fits(&address, right), "{right}");
        }
        for wrong in [r"c:\apps\discord\old\discord.exe", r"c:\apps\discord\app-1.0.9\update.exe", r"c:\apps\discord\app-1.0.9\x\discord.exe", r"c:\apps\discordptb\app-1.0.9\discord.exe"] {
            assert!(!fits(&address, wrong), "{wrong}");
        }
        assert_eq!((in_versions(r"shell:appsfolder\a.exe"), in_versions(r"c:\a.lnk")), (None, None));
    }

    /// Które skróty stoją za otwartymi teraz programami. Tylko czyta, ale zależy od tego, co jest otwarte.
    #[test]
    #[ignore]
    fn open_programs_have_their_shortcuts() {
        let _com = Com::new();
        let home = std::env::var("USERPROFILE").unwrap();
        let files = [format!("{home}\\Desktop"), "C:\\Users\\Public\\Desktop".into()].into_iter().flat_map(|folder| std::fs::read_dir(folder).into_iter().flatten().flatten());
        let apps = crate::shell::list_apps().unwrap().into_iter().map(|app| app.target);
        let pins: Vec<Pin> = files.map(|file| file.path().to_string_lossy().into_owned()).chain(apps).map(|target| Pin { also: groups_of(&target), item: Item { name: String::new(), target } }).collect();
        for group in crate::taskbar::open_programs() {
            let standing: Vec<_> = pins.iter().filter(|pin| pin.stands_for(&group.to_lowercase())).map(|pin| pin.item.target.rsplit('\\').next().unwrap()).collect();
            println!("{group} <- {standing:?}");
        }
    }

    /// Na skrótach z tego komputera, więc tylko na żądanie.
    #[test]
    #[ignore]
    fn shortcuts_lead_to_their_programs() {
        let _com = Com::new();
        let home = std::env::var("USERPROFILE").unwrap();
        let other = std::env::var("SHORTCUTS").ok(); // folder z własnymi skrótami do sprawdzenia
        for folder in [format!("{home}\\Desktop"), "C:\\Users\\Public\\Desktop".into()].into_iter().chain(other) {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                println!("{:?} -> {:?}", entry.file_name(), groups_of(&entry.path().to_string_lossy()));
            }
        }
        for app in crate::shell::list_apps().unwrap().iter().take(25) {
            println!("{} | {} -> {:?}", app.name, app.target, groups_of(&app.target));
        }
    }
}
