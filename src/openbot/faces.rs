//! Własne obrazki agentów OpenBota. OpenBot nie podaje, jak jego agenci wyglądają, więc człowiek może wkleić
//! ich wygląd w Centrum. Wszystkie leżą w jednym pliku obok ustawień, tylko na tym komputerze. Kto własnego nie ma,
//! dostaje obrazek z folderu, jeśli człowiek go wskazał (`folder`).

use super::{folder::{self, Look}, OpenBot};

use crate::{
    config::{read_patiently, Store},
    start_icon, Reply,
};
use std::{
    collections::BTreeMap,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
    sync::Mutex,
};
use tauri::{async_runtime::spawn_blocking, AppHandle, Emitter, Manager};

/// Numer agenta i jego obrazek jako adres `data:`.
type Faces = BTreeMap<String, String>;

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
    all.into_iter().filter_map(|(id, uri)| Some((id, uri.as_str().filter(|uri| uri.starts_with("data:image/png;base64,"))?.to_owned()))).take(MOST).collect()
}

fn put(faces: &mut Faces, id: String, image: Option<String>) -> Reply<()> {
    let Some(image) = image else {
        faces.remove(&id);
        return Ok(());
    };
    if id.is_empty() || id.len() > 200 || faces.len() >= MOST && !faces.contains_key(&id) {
        return Err(words::pick("Nie da się zapisać obrazka tego agenta.", "The picture of this agent cannot be saved.").into());
    }
    faces.insert(id, crate::shell::data_uri(&start_icon::picture(&image)?));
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
        let own = own(&app).into_iter().map(|(id, image)| (id, Look::Plain(image))).collect();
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

/// Zapisuje obrazek agenta, a bez `image` go usuwa.
#[tauri::command]
pub async fn openbot_face(app: AppHandle, id: String, image: Option<String>) -> Reply<()> {
    let work = move || {
        let _one = WRITING.lock().unwrap();
        let to = file(&app);
        // Pliku, którego nie da się teraz odczytać, nie wolno nadpisać pustym.
        let failed = |e: std::io::Error| words::say!("Nie udało się zapisać obrazka: {e}", "The picture could not be saved: {e}");
        let mut faces = read_patiently(&to).map_err(failed)?.map(|text| parse(&text)).unwrap_or_default();
        put(&mut faces, id, image)?;
        let draft = to.with_extension("tmp");
        let write = || {
            fs::create_dir_all(app.state::<Store>().folder())?;
            fs::write(&draft, serde_json::to_vec(&faces)?)?;
            fs::rename(&draft, &to)
        };
        write().map_err(failed)?;
        changed(&app);
        Ok(())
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

    #[test]
    fn a_picture_is_checked_and_can_be_removed() {
        let mut faces = parse(br#"{ "a": "data:image/png;base64,AA" }"#);
        assert!(put(&mut faces, "b".into(), Some("data:image/png;base64,AAAA".into())).is_err() && faces.len() == 1);
        put(&mut faces, "a".into(), None).unwrap();
        put(&mut faces, "a".into(), None).unwrap();
        assert!(faces.is_empty());
    }
}
