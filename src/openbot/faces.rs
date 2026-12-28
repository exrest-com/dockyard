//! Własne obrazki agentów OpenBota. OpenBot nie podaje, jak jego agenci wyglądają, więc człowiek może wkleić
//! ich wygląd w Centrum. Wszystkie leżą w jednym pliku obok ustawień, tylko na tym komputerze. Kto własnego nie ma,
//! dostaje obrazek z folderu, jeśli człowiek go wskazał (`folder`).

use super::{
    folder::{self, Look, Picked},
    OpenBot,
};

use crate::{
    config::{read_patiently, Store},
    shell, start_icon, Reply,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    collections::BTreeMap,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
    sync::Mutex,
};
use tauri::{async_runtime::spawn_blocking, AppHandle, Emitter, Manager, WebviewWindow};
use windows::Win32::Foundation::HWND;

/// Numer agenta i jego obrazek.
type Faces = BTreeMap<String, Look>;

const MOST: usize = 200;
/// Dwa szybkie wybory mogą zapisywać naraz.
static WRITING: Mutex<()> = Mutex::new(());
/// Skrót ostatniej odpowiedzi dla stron.
static TOLD: Mutex<Option<u64>> = Mutex::new(None);

fn file(app: &AppHandle) -> PathBuf {
    app.state::<Store>().folder().join("openbot-faces.json")
}

/// Zepsuty wpis nie zabiera ze sobą pozostałych.
fn parse(text: &[u8]) -> Faces {
    let all: BTreeMap<String, serde_json::Value> = serde_json::from_slice(text).unwrap_or_default();
    all.into_iter().filter_map(|(id, look)| Some((id, Look::read(&look)?))).take(MOST).collect()
}

fn put(faces: &mut Faces, id: String, look: Option<Look>) -> Reply<()> {
    let Some(look) = look else {
        faces.remove(&id);
        return Ok(());
    };
    if id.is_empty() || id.len() > 200 || faces.len() >= MOST && !faces.contains_key(&id) {
        return Err(words::pick("Nie da się zapisać obrazka tego agenta.", "The picture of this agent cannot be saved.").into());
    }
    faces.insert(id, look);
    Ok(())
}

/// Każe wszystkim stronom zapytać o obrazki jeszcze raz. Pierwsza odpowiedź jest wtedy nowa dla każdej, więc nie trzeba o niej mówić drugi raz.
pub fn changed(app: &AppHandle) {
    *TOLD.lock().unwrap() = None;
    let _ = app.emit("openbot-faces", ());
}

fn own(app: &AppHandle) -> Faces {
    read_patiently(&file(app)).ok().flatten().map(|text| parse(&text)).unwrap_or_default()
}

/// Obrazki wszystkich agentów: wybrane przez człowieka, a dla reszty z folderu.
#[tauri::command]
pub async fn openbot_faces(app: AppHandle) -> BTreeMap<String, Look> {
    let read = move || {
        let own = own(&app);
        let Some(from) = folder::chosen(&app) else { return own };
        let agents = app.state::<OpenBot>().view.lock().unwrap().as_ref().and_then(|view| view.agents.clone()).unwrap_or_default();
        // Losują wszyscy, także ci z własnym obrazkiem, żeby jego wybranie nie zmieniało twarzy pozostałych.
        let crew: Vec<_> = agents.into_iter().take(MOST).map(|agent| (agent.id, agent.name)).collect();
        let mut faces = if crew.is_empty() { BTreeMap::new() } else { folder::deal(&from, &crew) };
        faces.extend(own);
        // W folderze mogło się coś zmienić, a pozostałe strony, na przykład pasek, tego nie widzą.
        let mark = { let mut sum = DefaultHasher::new(); faces.hash(&mut sum); sum.finish() };
        if TOLD.lock().unwrap().replace(mark).is_some_and(|before| before != mark) {
            let _ = app.emit("openbot-faces", ());
        }
        faces
    };
    spawn_blocking(read).await.unwrap_or_default()
}

/// Kto ma obrazek wybrany przez człowieka: tylko taki da się usunąć.
#[tauri::command]
pub async fn openbot_faces_own(app: AppHandle) -> Vec<String> {
    spawn_blocking(move || own(&app).into_keys().collect()).await.unwrap_or_default()
}

fn save(app: &AppHandle, id: String, look: Option<Look>) -> Reply<()> {
    let _one = WRITING.lock().unwrap();
    let to = file(app);
    // Pliku, którego nie da się teraz odczytać, nie wolno nadpisać pustym.
    let failed = |e: std::io::Error| words::say!("Nie udało się zapisać obrazka: {e}", "The picture could not be saved: {e}");
    let mut faces = read_patiently(&to).map_err(failed)?.map(|text| parse(&text)).unwrap_or_default();
    put(&mut faces, id, look)?;
    let draft = to.with_extension("tmp");
    let write = || {
        fs::create_dir_all(app.state::<Store>().folder())?;
        fs::write(&draft, serde_json::to_vec(&faces)?)?;
        fs::rename(&draft, &to)
    };
    write().map_err(failed)?;
    changed(app);
    Ok(())
}

/// Zapisuje obrazek agenta, a bez `image` go usuwa.
#[tauri::command]
pub async fn openbot_face(app: AppHandle, id: String, image: Option<String>) -> Reply<()> {
    let work = move || save(&app, id, image.map(|image| start_icon::picture(&image).map(|png| Look::Plain(shell::data_uri(&png)))).transpose()?);
    spawn_blocking(work).await.map_err(|e| e.to_string())?
}

/// Pyta o plik z obrazkiem agenta. Postać z warstwami zapisuje od razu, a zwykły obrazek oddaje stronie (base64), żeby zdjęła z niego tło.
#[tauri::command]
pub async fn openbot_face_pick(window: WebviewWindow, id: String) -> Reply<Option<String>> {
    let app = window.app_handle().clone();
    let owner = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
    let work = move || match folder::pick_one(&app, HWND(owner as _))? {
        Some(Picked::Alive(look)) => save(&app, id, Some(look)).map(|()| None),
        Some(Picked::Still(bytes)) => Ok(Some(STANDARD.encode(bytes))),
        None => Ok(None),
    };
    spawn_blocking(work).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_entries_do_not_take_the_rest() {
        assert_eq!(parse(br#"{ "a": "data:image/png;base64,AA", "b": 7, "c": "https://example.org/a.png" }"#).into_keys().collect::<Vec<_>>(), ["a"]);
        assert!(parse(b"nie").is_empty() && parse(b"[]").is_empty());
    }

    /// Postać z oczami w osobnym pliku ma mrugać także po ponownym uruchomieniu.
    #[test]
    fn a_living_picture_comes_back_from_the_file() {
        let png = |what: &str| format!("data:image/png;base64,{what}");
        let look = Look::Living { body: png("AA"), eyes: [("usual", png("BB")), ("happy", png("CC"))].into(), at: [50, 40] };
        let mut faces = Faces::new();
        put(&mut faces, "a".into(), Some(look.clone())).unwrap();
        assert_eq!(parse(&serde_json::to_vec(&faces).unwrap()), faces);
        // Nieznana mina znika, a bez zwykłych oczu albo z cudzym adresem nie ma postaci.
        let text = r#"{ "a": { "body": "data:image/png;base64,AA", "eyes": { "usual": "data:image/png;base64,BB", "sad": "data:image/png;base64,DD" }, "at": [500, 40] },
            "b": { "body": "data:image/png;base64,AA", "eyes": { "happy": "data:image/png;base64,BB" }, "at": [50, 40] },
            "c": { "body": "https://example.org/a.png", "eyes": { "usual": "data:image/png;base64,BB" }, "at": [50, 40] } }"#;
        assert_eq!(parse(text.as_bytes()), [("a".to_owned(), Look::Living { body: png("AA"), eyes: [("usual", png("BB"))].into(), at: [100, 40] })].into());
    }

    #[test]
    fn a_picture_is_checked_and_can_be_removed() {
        let mut faces = parse(br#"{ "a": "data:image/png;base64,AA" }"#);
        assert!(start_icon::picture("data:image/png;base64,AAAA").is_err());
        assert!(put(&mut faces, "a".repeat(201), Some(Look::Plain("data:image/png;base64,AA".into()))).is_err() && faces.len() == 1);
        put(&mut faces, "a".into(), None).unwrap();
        put(&mut faces, "a".into(), None).unwrap();
        assert!(faces.is_empty());
    }
}
