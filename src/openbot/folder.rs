//! Folder z obrazkami dla agentów, którym człowiek nie wybrał własnego. Wskazuje go sam człowiek, a Dockyard tylko
//! z niego czyta. Każdy agent dostaje jeden obrazek i zawsze ten sam, także ten, który pojawi się później.
//!
//! Obok `Ada.png` mogą leżeć warstwy: `Ada.body.png` bez oczu i `Ada.eyes.png` z samymi oczami, a do nich miny, na
//! przykład `Ada.eyes-working.png`. Takiego agenta strona ożywia: mruga i rozgląda się (ui/openbot-life.js).

use super::faces;
use crate::{config::Store, shell, Reply};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::SystemTime,
};
use tauri::{async_runtime::spawn_blocking, AppHandle, Manager, WebviewWindow};
use windows::{
    core::{w, Error, HSTRING, PCWSTR},
    Win32::{
        Foundation::{ERROR_CANCELLED, HWND},
        System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER},
        UI::Shell::{
            Common::COMDLG_FILTERSPEC, FileOpenDialog, FOLDERID_Pictures, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, SHGetKnownFolderItem, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, KF_FLAG_DEFAULT,
            SIGDN_FILESYSPATH,
        },
    },
};

/// Tyle folderów w głąb, na przykład kształt i kolor.
const DEEP: usize = 3;
/// Tyle plików i folderów oglądamy najwyżej. Ktoś może wskazać cały dysk.
const MOST: usize = 20_000;
const HEAVY: u64 = 24 << 20;
const SIDE: u32 = 4096;
/// Taki bok dostają strony, jak obrazki wklejane w Centrum (ui/cutout.js). Twarz na pasku jest jeszcze mniejsza.
const FACE: u32 = 96;
/// Zepsutych obrazków nie sprawdzamy po kolei bez końca.
const TRIES: usize = 20;
/// Miny, które mogą mieć własne oczy: gdy agent pracuje, czeka na człowieka i gdy właśnie skończył.
const MOODS: [&str; 3] = ["working", "waiting", "happy"];

/// Wygląd agenta: jeden obrazek albo ciało i oczy osobno.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(untagged)]
pub enum Look {
    Plain(String),
    Living {
        body: String,
        /// Zwykłe są pod nazwą `usual`, a miny z `MOODS` tylko wtedy, gdy ktoś je narysował.
        eyes: BTreeMap<&'static str, String>,
        /// Środek oczu w procentach obrazka. Powieki zamykają się do niego.
        at: [u8; 2],
    },
}

impl Look {
    /// Wygląd zapisany wcześniej w pliku.
    pub fn read(from: &Value) -> Option<Self> {
        let image = |from: &Value| from.as_str().filter(|uri| uri.starts_with("data:image/png;base64,")).map(str::to_owned);
        if from.is_string() {
            return image(from).map(Self::Plain);
        }
        let eyes: BTreeMap<_, _> = MOODS.into_iter().chain(["usual"]).filter_map(|mood| Some((mood, image(&from["eyes"][mood])?))).collect();
        let at = |i: usize| from["at"][i].as_u64().map_or(50, |part| part.min(100) as u8);
        eyes.contains_key("usual").then_some(Self::Living { body: image(&from["body"])?, eyes, at: [at(0), at(1)] })
    }
}

/// Warstwa cudzego obrazka, a nie obrazek dla agenta.
fn is_layer(file: &Path) -> bool {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    stem.rsplit_once('.').is_some_and(|(_, end)| end == "body" || end == "eyes" || end.starts_with("eyes-"))
}

/// Obrazek z warstwami, który człowiek wskazał dla jednego agenta. Mógł kliknąć też samą warstwę. Zwykły obrazek nic tu nie daje.
fn alive(file: &Path) -> Option<Look> {
    let whole = if is_layer(file) { file.with_extension("").with_extension("png") } else { file.to_owned() };
    look(&whole, |file| small(file, &mut BTreeMap::new())).filter(|look| matches!(look, Look::Living { .. }))
}

/// Co człowiek wybrał dla jednego agenta: żywą postać albo zwykły obrazek, który wytnie dopiero strona.
pub enum Picked {
    Alive(Look),
    Still(Vec<u8>),
}

/// Pyta o plik oknem Windows, od razu w folderze z obrazkami, jeśli człowiek go wskazał.
pub fn pick_one(app: &AppHandle, owner: HWND) -> Reply<Option<Picked>> {
    let Some(file) = ask(owner, Some(chosen(app))).map_err(closed)? else { return Ok(None) };
    if let Some(look) = alive(&file) {
        return Ok(Some(Picked::Alive(look)));
    }
    let light = fs::metadata(&file).is_ok_and(|about| about.len() <= HEAVY);
    let bytes = light.then(|| fs::read(&file).ok()).flatten();
    bytes.map(|bytes| Some(Picked::Still(bytes))).ok_or_else(|| words::pick("Nie udało się odczytać tego obrazka.", "This picture could not be read.").into())
}

fn closed(e: Error) -> String {
    words::say!("Nie udało się otworzyć okna wyboru: {}", "The dialog could not be opened: {}", e.message())
}

/// Obrazki z folderu i z folderów w nim. Plik i folder na „_” są dla człowieka, na przykład spis wszystkich postaci.
fn gather(folder: &Path, deep: usize, left: &mut usize, found: &mut Vec<PathBuf>) {
    for one in fs::read_dir(folder).into_iter().flatten().flatten() {
        if *left == 0 {
            return;
        }
        *left -= 1;
        let (path, Ok(kind)) = (one.path(), one.file_type()) else { continue };
        if one.file_name().to_string_lossy().starts_with('_') {
            continue;
        }
        // Skrót do folderu nie jest tu folderem, więc nie da się zapętlić.
        if kind.is_dir() && deep > 0 {
            gather(&path, deep - 1, left, found);
        } else if kind.is_file() && path.extension().is_some_and(|end| end.eq_ignore_ascii_case("png")) && !is_layer(&path) {
            found.push(path);
        }
    }
}

pub fn pictures(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    gather(folder, DEEP, &mut { MOST }, &mut found);
    found.sort();
    found
}

/// FNV-1a. Musi dawać to samo w każdej wersji programu, inaczej po aktualizacji agenci zamieniliby się twarzami.
fn weight(id: &str, name: &str) -> u64 {
    let mixed = id.bytes().chain([0]).chain(name.bytes()).fold(0xcbf2_9ce4_8422_2325, |sum: u64, byte| (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
    // Ostatnie litery mieszają tylko dolne bity, a porównujemy od górnych.
    (mixed ^ (mixed >> 32)).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

/// Same litery i cyfry, bo plik nie może się nazywać „CI/CD”.
fn bare(name: &str) -> String {
    name.chars().filter(|letter| letter.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Rozdaje obrazki agentom (numer i nazwa). Plik nazwany jak agent jest tylko jego. Pozostali losują z reszty, każdy
/// ze swojego numeru, i nikt nie dostaje zajętego, dopóki są wolne. Każdy obrazek losuje osobno, więc nowy plik
/// i nowy agent zmieniają wygląd tylko nielicznym. `load` daje gotowy obrazek albo nic, gdy plik jest zepsuty.
fn share<T>(folder: &Path, files: &[PathBuf], agents: &[(String, Option<String>)], mut load: impl FnMut(&Path) -> Option<T>) -> BTreeMap<String, T> {
    let owners: Vec<_> = agents.iter().map(|(id, name)| [bare(id), bare(name.as_deref().unwrap_or_default())]).collect();
    let stems: Vec<_> = files.iter().map(|file| bare(&file.file_stem().unwrap_or_default().to_string_lossy())).collect();
    let is_for = |stem: &String, owner: &[String; 2]| !stem.is_empty() && owner.contains(stem);
    let mut dealt = BTreeMap::new();
    let mut rest = Vec::new();
    for ((id, _), owner) in agents.iter().zip(&owners) {
        match files.iter().zip(&stems).filter(|(_, stem)| is_for(stem, owner)).find_map(|(file, _)| load(file)) {
            Some(image) => drop(dealt.insert(id.clone(), image)),
            None => rest.push(id),
        }
    }
    let free: Vec<_> = files.iter().zip(&stems).filter(|(_, stem)| !owners.iter().any(|owner| is_for(stem, owner))).map(|(file, _)| (file, file.strip_prefix(folder).unwrap_or(file).to_string_lossy())).collect();
    let mut taken = HashSet::new();
    rest.sort(); // OpenBot może podać agentów za każdym razem w innej kolejności
    for id in rest {
        let mut all: Vec<_> = free.iter().map(|(file, name)| (weight(id, name), *file)).collect();
        all.sort_unstable_by(|a, b| b.cmp(a));
        let (used, unused): (Vec<_>, Vec<_>) = all.into_iter().map(|(_, file)| file).partition(|file| taken.contains(file));
        if let Some((file, image)) = unused.into_iter().take(TRIES).chain(used.into_iter().take(1)).find_map(|file| Some((file, load(file)?))) {
            taken.insert(file);
            dealt.insert(id.clone(), image);
        }
    }
    dealt
}

/// Zmniejszony obrazek: adres `data:`, z jakiej wielkości powstał i gdzie jest środek tego, co na nim widać.
#[derive(Clone, Debug, PartialEq)]
struct Shrunk {
    uri: String,
    from: (u32, u32),
    middle: [u8; 2],
}

/// Obrazek na kwadracie o boku najwyżej `FACE`. Niekwadratowy staje na środku.
fn shrink(png: &[u8]) -> Option<Shrunk> {
    let mut decoder = png::Decoder::new(png);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let (width, height) = reader.info().size();
    let side = width.max(height);
    if side > SIDE {
        return None;
    }
    let mut dots = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut dots).ok()?;
    let (parts, line) = (info.color_type.samples(), info.line_size);
    let dot = |x: u32, y: u32| {
        let one = &dots[y as usize * line + x as usize * parts..][..parts];
        let (color, alpha) = if parts % 2 == 0 { one.split_at(parts - 1) } else { (one, &[255][..]) };
        [color[0], color[color.len() / 2], color[color.len() - 1], alpha[0]].map(f32::from)
    };
    let out = side.min(FACE);
    // Które punkty obrazka i w jakiej części wchodzą w `at`-ty punkt wyniku.
    let covers = |at: u32, long: u32| {
        let step = side as f32 / out as f32;
        let from = at as f32 * step - ((side - long) / 2) as f32;
        let (first, last) = (from.max(0.0) as u32, ((from + step).ceil().max(0.0) as u32).min(long));
        (first..last).map(move |i| (i, (from + step).min(i as f32 + 1.0) - from.max(i as f32))).filter(|(_, part)| *part > 0.0)
    };
    let area = (side as f32 / out as f32).powi(2);
    let mut small = Vec::with_capacity((out * out * 4) as usize);
    for y in 0..out {
        for x in 0..out {
            let mut sum = [0.0_f32; 4];
            for (row, tall) in covers(y, height) {
                for (column, wide) in covers(x, width) {
                    let [r, g, b, a] = dot(column, row);
                    // Kolor waży tyle, ile go widać, inaczej brzegi dostałyby barwę tego, co przezroczyste.
                    let part = tall * wide * a;
                    sum = [sum[0] + r * part, sum[1] + g * part, sum[2] + b * part, sum[3] + part];
                }
            }
            let [r, g, b, a] = sum;
            let seen = a.max(f32::MIN_POSITIVE);
            small.extend([r / seen, g / seen, b / seen, a / area].map(|value| value.round() as u8));
        }
    }
    let middle = |line: fn(usize, usize) -> usize| {
        let seen = || small.chunks_exact(4).enumerate().filter(|(_, dot)| dot[3] > 127).map(|(i, _)| line(i, out as usize));
        ((seen().min().unwrap_or(0) + seen().max().map_or(out as usize, |last| last + 1)) * 50 / out as usize) as u8
    };
    let middle = [middle(|i, side| i % side), middle(|i, side| i / side)];
    Some(Shrunk { uri: shell::data_uri(&shell::encode_png(out, out, &small)?), from: (width, height), middle })
}

/// Obrazek już zmniejszony: kiedy plik się zmienił, ile waży i co z niego wyszło. Zepsuty zostaje jako `None`.
type Small = (Option<SystemTime>, u64, Option<Shrunk>);

/// O to samo pytają wszystkie strony naraz, więc pierwsza zmniejsza, a pozostałe na nią czekają.
static READY: Mutex<BTreeMap<PathBuf, Small>> = Mutex::new(BTreeMap::new());

fn small(file: &Path, ready: &mut BTreeMap<PathBuf, Small>) -> Option<Shrunk> {
    let about = fs::metadata(file).ok()?;
    let (when, size) = (about.modified().ok(), about.len());
    match ready.get(file) {
        Some((known, weighed, image)) if (*known, *weighed) == (when, size) => image.clone(),
        _ => {
            // Pliku, którego nie da się teraz odczytać, nie wolno zapamiętać jako zepsutego: może być zajęty albo jeszcze w chmurze.
            let png = if size <= HEAVY { fs::read(file).ok()? } else { Vec::new() };
            let image = shrink(&png);
            ready.insert(file.to_owned(), (when, size, image.clone()));
            image
        }
    }
}

/// Obrazek z warstwami, jeśli leżą obok. Warstwa innej wielkości nie trafiłaby na swoje miejsce, więc się nie liczy.
fn look(file: &Path, mut load: impl FnMut(&Path) -> Option<Shrunk>) -> Option<Look> {
    let whole = load(file)?;
    let mut layer = |end: &str| load(&file.with_extension(format!("{end}.png"))).filter(|layer| layer.from == whole.from);
    let Some((body, usual)) = layer("body").and_then(|body| Some((body, layer("eyes")?))) else { return Some(Look::Plain(whole.uri)) };
    let moods = MOODS.into_iter().filter_map(|mood| Some((mood, layer(&format!("eyes-{mood}"))?.uri)));
    Some(Look::Living { body: body.uri, at: usual.middle, eyes: moods.chain([("usual", usual.uri)]).collect() })
}

/// Obrazki z folderu dla podanych agentów.
pub fn deal(folder: &Path, agents: &[(String, Option<String>)]) -> BTreeMap<String, Look> {
    let files = pictures(folder);
    let mut ready = READY.lock().unwrap_or_else(PoisonError::into_inner);
    let mut asked = HashSet::new();
    let dealt = share(folder, &files, agents, |file| {
        look(file, |file| {
            asked.insert(file.to_owned());
            small(file, &mut ready)
        })
    });
    ready.retain(|file, _| asked.contains(file));
    dealt
}

pub fn chosen(app: &AppHandle) -> Option<PathBuf> {
    app.state::<Store>().peek(|config| config.openbot_folder.clone())
}

/// Co o folderze wie Centrum.
#[derive(Serialize)]
pub struct Folder {
    name: String,
    path: String,
    /// Ile jest w nim obrazków. Zero także wtedy, gdy folderu już nie ma.
    count: usize,
}

#[tauri::command]
pub async fn openbot_folder(app: AppHandle) -> Option<Folder> {
    let look = move || {
        let path = chosen(&app)?;
        let name = path.file_name().map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy()).into_owned();
        Some(Folder { name, count: pictures(&path).len(), path: path.to_string_lossy().into_owned() })
    };
    spawn_blocking(look).await.ok().flatten()
}

fn save(app: &AppHandle, folder: Option<PathBuf>) -> Reply<()> {
    app.state::<Store>().update(|config| config.openbot_folder = folder)?;
    faces::changed(app);
    Ok(())
}

/// Pyta o folder oknem Windows. Zamknięte bez wyboru niczego nie zmienia.
#[tauri::command]
pub async fn openbot_folder_pick(window: WebviewWindow) -> Reply<()> {
    let app = window.app_handle().clone();
    let owner = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
    let work = move || {
        let Some(folder) = ask(HWND(owner as _), None).map_err(closed)? else { return Ok(()) };
        if !pictures(&folder).iter().take(TRIES).any(|file| small(file, &mut BTreeMap::new()).is_some()) {
            return Err(words::pick("W tym folderze nie ma obrazków PNG.", "There are no PNG pictures in this folder.").into());
        }
        save(&app, Some(folder))
    };
    spawn_blocking(work).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn openbot_folder_drop(app: AppHandle) -> Reply<()> {
    save(&app, None)
}

/// Bez `picture` pyta o folder, a z nim o obrazek, w podanym folderze.
fn ask(owner: HWND, picture: Option<Option<PathBuf>>) -> windows::core::Result<Option<PathBuf>> {
    let _com = shell::Com::new();
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM | if picture.is_some() { FOS_FILEMUSTEXIST } else { FOS_PICKFOLDERS })?;
        dialog.SetTitle(&HSTRING::from(if picture.is_some() { words::pick("Obrazek agenta", "Picture of the agent") } else { words::pick("Folder z obrazkami agentów", "Folder with pictures of agents") }))?;
        if let Some(from) = picture {
            let name = HSTRING::from(words::pick("Obrazki", "Pictures"));
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: w!("*.png;*.jpg;*.jpeg;*.webp;*.gif;*.bmp;*.avif;*.svg") }])?;
            if let Some(from) = from.and_then(|from| SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(from.as_path()), None).ok()) {
                let _ = dialog.SetFolder(&from);
            }
        }
        if let Ok(pictures) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None) {
            let _ = dialog.SetDefaultFolder(&pictures); // Windows i tak pamięta ostatnio wybrany
        }
        match dialog.Show(Some(owner)) {
            Err(e) if e == Error::from(ERROR_CANCELLED) => return Ok(None),
            shown => shown?,
        }
        let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let folder = path.to_string();
        CoTaskMemFree(Some(path.0 as _));
        Ok(Some(PathBuf::from(folder?)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;

    fn png(side: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let mut maker = png::Encoder::new(&mut out, side, side);
        maker.set_color(png::ColorType::Rgb);
        maker.write_header().unwrap().write_image_data(&vec![90; (side * side * 3) as usize]).unwrap();
        out
    }

    struct Room(PathBuf);
    impl Room {
        fn new(name: &str, files: &[&str]) -> Self {
            let folder = std::env::temp_dir().join(format!("dockyard-twarze-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            for file in files {
                let to = folder.join(file);
                fs::create_dir_all(to.parent().unwrap()).unwrap();
                fs::write(to, png(8)).unwrap();
            }
            Self(folder)
        }
        /// Kto dostał który plik; `broken` to pliki, których nie da się odczytać.
        fn dealt(&self, agents: &[(&str, Option<&str>)], broken: &[&str]) -> Vec<String> {
            let agents: Vec<_> = agents.iter().map(|(id, name)| (id.to_string(), name.map(str::to_owned))).collect();
            let files = pictures(&self.0);
            let mut dealt = share(&self.0, &files, &agents, |file| Some(file.strip_prefix(&self.0).unwrap().to_string_lossy().replace('\\', "/")).filter(|name| !broken.contains(&&**name)));
            agents.iter().map(|(id, _)| dealt.remove(id).unwrap_or_default()).collect()
        }
    }
    impl Drop for Room {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_pictures_meant_for_agents_are_found() {
        let room = Room::new("szukanie", &["a.png", "B.PNG", "_wszystkie.png", "c.txt", "duszek/niebieski/zła.png", "_szkice/d.png", "1/2/3/e.png", "1/2/3/4/f.png"]);
        let mut found: Vec<_> = pictures(&room.0).iter().map(|file| file.file_name().unwrap().to_string_lossy().into_owned()).collect();
        found.sort();
        assert_eq!(found, ["B.PNG", "a.png", "e.png", "zła.png"]);
        assert!(pictures(&room.0.join("nie ma")).is_empty());
    }

    #[test]
    fn a_picture_named_after_an_agent_is_only_for_that_agent() {
        let room = Room::new("nazwy", &["Listonosz.png", "ci-cd.png", "x/agent-7.png", "x/1.png"]);
        let crew = [("agent-1", Some(" LISTONOSZ ")), ("agent-7", Some("Ada")), ("agent-3", Some("CI/CD")), ("agent-4", Some("Ewa"))];
        assert_eq!(room.dealt(&crew, &[]), ["Listonosz.png", "x/agent-7.png", "ci-cd.png", "x/1.png"]);
        // Bez wolnych obrazków lepszy jest rysunek niż cudza twarz.
        assert_eq!(room.dealt(&crew, &["x/1.png"]), ["Listonosz.png", "x/agent-7.png", "ci-cd.png", ""]);
        assert_eq!(room.dealt(&crew, &["Listonosz.png"])[0], "x/1.png", "zepsuty nie zostawia agenta z niczym");
        assert_eq!(room.dealt(&[("---", Some("!"))], &[]).len(), 1, "z nazwy bez liter nie wynika żaden plik");
    }

    #[test]
    fn the_rest_get_different_ones_and_keep_them() {
        let names: Vec<_> = (0..30).map(|i| format!("{}/{i}.png", i % 7)).collect();
        let room = Room::new("losowanie", &names.iter().map(String::as_str).collect::<Vec<_>>());
        let ids: Vec<_> = (0..12).map(|i| format!("agent-{i:02}")).collect();
        let crew: Vec<_> = ids.iter().map(|id| (id.as_str(), None)).collect();
        let first = room.dealt(&crew, &[]);
        assert_eq!(first.iter().collect::<HashSet<_>>().len(), 12, "{first:?}");
        let mut turned = crew.clone();
        turned.reverse();
        let mut back = room.dealt(&turned, &[]);
        back.reverse();
        assert_eq!(back, first, "kolejność z OpenBota nic nie znaczy");
        // Nowy agent i nowy obrazek zmieniają coś najwyżej kilku.
        let changed = |now: &[String]| now.iter().zip(&first).filter(|(now, before)| now != before).count();
        assert_eq!(changed(&room.dealt(&[&crew[..], &[("agent-99", None)]].concat(), &[])), 0);
        fs::write(room.0.join("nowy.png"), png(8)).unwrap();
        assert!(changed(&room.dealt(&crew, &[])) <= 3);
        // Gdy agentów jest więcej niż obrazków, nikt nie zostaje bez twarzy.
        let few = Room::new("mało", &["1.png", "2.png"]);
        assert!(few.dealt(&crew, &[]).iter().all(|got| !got.is_empty()));
        // Ten wynik nie może się zmienić w żadnej następnej wersji.
        assert_eq!(weight("agent-1", "a.png"), 1_360_778_146_986_206_979);
    }

    fn dots_of(image: &Shrunk) -> (u32, Vec<[u8; 4]>) {
        let image = shell::window_icon(&base64::engine::general_purpose::STANDARD.decode(image.uri.rsplit_once(',').unwrap().1).unwrap()).unwrap();
        assert_eq!(image.width(), image.height());
        (image.width(), image.rgba().chunks_exact(4).map(|dot| dot.try_into().unwrap()).collect())
    }

    #[test]
    fn large_pictures_become_small_and_keep_their_colours() {
        let seen = |png: &[u8]| dots_of(&shrink(png).unwrap());
        let (side, dots) = seen(&png(1254));
        assert_eq!((side, dots[0], dots[5000]), (FACE, [90, 90, 90, 255], [90, 90, 90, 255]));
        assert_eq!(seen(&png(8)).0, 8, "małego nie ma po co powiększać");
        // Szeroki staje na środku, a przezroczysty brzeg nie zmienia koloru tego, co widać.
        let wide: Vec<u8> = (0..200 * 100).flat_map(|i| if i % 200 < 100 { [200, 40, 10, 255] } else { [0, 0, 0, 0] }).collect();
        let (side, dots) = seen(&shell::encode_png(200, 100, &wide).unwrap());
        let at = |x: u32, y: u32| dots[(y * side + x) as usize];
        assert_eq!((side, at(10, 5)[3], at(10, 48), at(80, 48)[3]), (FACE, 0, [200, 40, 10, 255], 0));
        assert!(dots.iter().all(|[r, g, b, a]| *a == 0 || [*r, *g, *b] == [200, 40, 10]));
        assert!(shrink(b"to nie obrazek").is_none() && shrink(&png(SIDE + 1)).is_none());
    }

    #[test]
    fn a_picture_with_layers_comes_alive() {
        let room = Room::new("warstwy", &["Ada.png", "Ada.body.png", "Ada.Eyes.PNG", "Ewa.png", "Ewa.body.png", "Jan.png", "Jan.body.png", "Jan.eyes.png", "v1.2.png"]);
        let names: Vec<_> = pictures(&room.0).iter().map(|file| file.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["Ada.png", "Ewa.png", "Jan.png", "v1.2.png"], "warstwa nie jest obrazkiem dla agenta");
        // Oczy w prawej górnej ćwiartce.
        let eyes: Vec<u8> = (0..64).flat_map(|i| if i % 8 >= 4 && i / 8 < 4 { [20, 20, 30, 255] } else { [0; 4] }).collect();
        fs::write(room.0.join("Ada.eyes.png"), shell::encode_png(8, 8, &eyes).unwrap()).unwrap();
        fs::write(room.0.join("Ada.eyes-happy.png"), png(8)).unwrap();
        fs::write(room.0.join("Ada.eyes-working.png"), png(16)).unwrap(); // innej wielkości
        fs::write(room.0.join("Jan.eyes.png"), png(16)).unwrap();
        let seen = |name: &str| look(&room.0.join(name), |file| small(file, &mut BTreeMap::new())).unwrap();
        let Look::Living { body, eyes, at } = seen("Ada.png") else { panic!("Ada ma warstwy") };
        assert_eq!((eyes.keys().copied().collect::<Vec<_>>(), at), (vec!["happy", "usual"], [75, 25]));
        assert!(body.starts_with("data:image/png;base64,") && eyes["usual"] != body);
        for plain in ["Ewa.png", "Jan.png", "v1.2.png"] {
            assert!(matches!(seen(plain), Look::Plain(_)), "{plain}");
        }
        assert!(look(&room.0.join("Nikt.png"), |file| small(file, &mut BTreeMap::new())).is_none());
        // Wskazana ręcznie też ożywa, nawet gdy człowiek kliknął same oczy albo minę.
        for file in ["Ada.png", "Ada.eyes.png", "Ada.eyes-happy.png", "Ada.body.png"] {
            assert_eq!(alive(&room.0.join(file)), Some(seen("Ada.png")), "{file}");
        }
        assert!(["Ewa.png", "Jan.eyes.png", "v1.2.png", "Nikt.png"].iter().all(|file| alive(&room.0.join(file)).is_none()));
        // Strona rozpoznaje je po tym, że nie są samym napisem.
        assert!(serde_json::to_value(seen("Ewa.png")).unwrap().is_string());
        assert_eq!(serde_json::to_value(seen("Ada.png")).unwrap()["at"], serde_json::json!([75, 25]));
    }

    #[test]
    fn a_changed_file_is_read_again() {
        let room = Room::new("zmiany", &["Ada.png"]);
        let (file, mut ready) = (room.0.join("Ada.png"), BTreeMap::new());
        let first = small(&file, &mut ready);
        assert!(first.is_some() && small(&file, &mut ready) == first);
        fs::write(&file, b"to nie obrazek").unwrap();
        assert_eq!(small(&file, &mut ready), None);
        // Tego nie da się odczytać tylko teraz, więc następnym razem trzeba spróbować znowu.
        let busy = room.0.join("Ewa.png");
        fs::create_dir(&busy).unwrap();
        assert!(small(&busy, &mut ready).is_none() && !ready.contains_key(&busy));
        assert_eq!(deal(&room.0, &[("agent-1".into(), Some("Ada".into()))]).len(), 0);
    }
}
