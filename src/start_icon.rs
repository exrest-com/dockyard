//! Znak na przycisku Start: jeden z tych, które rysuje strona (ui/start-icon.js), albo własny obrazek człowieka.

use crate::{
    config::{lenient, read_patiently, Store},
    look, shell, Reply,
};
use serde::{Deserialize, Deserializer, Serialize};
use std::{fs, io, path::PathBuf};
use tauri::{async_runtime::spawn_blocking, AppHandle, Manager};

/// Strona zmniejsza obrazek przed wysłaniem, więc większy nie pochodzi od niej.
const SIDE: u32 = 256;
const LIMIT: usize = 512 * 1024;

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mark {
    /// Według stylu: okienka na wyspach, a kontenery na pasie.
    #[default]
    Auto,
    Dockyard,
    Windows,
    Apple,
    Dots,
    Rocket,
    Own,
}

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sign {
    pub mark: Mark,
    /// Rośnie z każdym nowym obrazkiem, żeby strony wiedziały, kiedy wczytać go od nowa.
    pub stamp: u32,
}

/// Nieznany znak, na przykład z nowszej wersji, nie może zabrać ze sobą innych ustawień.
pub fn from_file<'de, D: Deserializer<'de>>(from: D) -> Result<Sign, D::Error> {
    Ok(lenient(from)?.unwrap_or_default())
}

const FILE: &str = "start.png";

/// Gdzie leży mały obrazek. Oryginału nie trzymamy.
pub fn file(app: &AppHandle, name: &str) -> PathBuf {
    app.state::<Store>().folder().join(name)
}

/// Obrazek od strony: PNG rozsądnej wielkości, który naprawdę da się odczytać.
pub fn picture(uri: &str) -> Reply<Vec<u8>> {
    let png = shell::from_data_uri(uri);
    let good = png.len() <= LIMIT && shell::window_icon(&png).is_some_and(|image| image.width() <= SIDE && image.height() <= SIDE);
    good.then_some(png).ok_or_else(|| words::pick("Nie udało się odczytać tego obrazka.", "This picture could not be read.").into())
}

/// Zapisuje obrazek od strony pod `name` w folderze ustawień.
pub fn keep(app: &AppHandle, name: &str, image: &str) -> Reply<()> {
    let (png, to) = (picture(image)?, file(app, name));
    let draft = to.with_extension("tmp");
    let write = || {
        fs::create_dir_all(app.state::<Store>().folder())?;
        fs::write(&draft, png)?;
        fs::rename(&draft, &to)
    };
    write().map_err(|e: io::Error| words::say!("Nie udało się zapisać obrazka: {e}", "The picture could not be saved: {e}"))
}

/// Zapisany obrazek jako adres `data:`.
pub fn kept(app: &AppHandle, name: &str) -> Option<String> {
    read_patiently(&file(app, name)).ok().flatten().map(|png| shell::data_uri(&png))
}

fn put(app: &AppHandle, change: impl FnOnce(&mut Sign)) -> Reply<()> {
    app.state::<Store>().update(|config| change(&mut config.start_sign))?;
    look::repaint(app);
    Ok(())
}

#[tauri::command]
pub async fn start_sign(app: AppHandle, mark: Mark) -> Reply<()> {
    if mark == Mark::Own && !file(&app, FILE).exists() {
        return Err(words::pick("Najpierw wybierz obrazek z dysku.", "First choose a picture from the disk.").into());
    }
    spawn_blocking(move || put(&app, |sign| sign.mark = mark)).await.map_err(|e| e.to_string())?
}

/// Zapisuje własny obrazek i od razu go stawia.
#[tauri::command]
pub async fn start_own(app: AppHandle, image: String) -> Reply<()> {
    let work = move || {
        keep(&app, FILE, &image)?;
        put(&app, |sign| *sign = Sign { mark: Mark::Own, stamp: sign.stamp.wrapping_add(1) })
    };
    spawn_blocking(work).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn start_picture(app: AppHandle) -> Option<String> {
    spawn_blocking(move || kept(&app, FILE)).await.ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn a_strange_sign_does_not_take_other_settings_with_it() {
        let read = |sign: &str| serde_json::from_str::<Config>(&format!(r#"{{ "always_visible": true, "start_sign": {sign} }}"#)).unwrap();
        assert_eq!(read(r#"{ "mark": "apple", "stamp": 3 }"#).start_sign, Sign { mark: Mark::Apple, stamp: 3 });
        for broken in [r#"{ "mark": "hexagon" }"#, "7", "null"] {
            let config = read(broken);
            assert!(config.always_visible && config.start_sign == Sign::default(), "{broken}");
        }
    }

    #[test]
    fn only_a_small_readable_picture_is_kept() {
        let icon = |side: u32| {
            let mut png = Vec::new();
            let mut encoder = png::Encoder::new(&mut png, side, side);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.write_header().unwrap().write_image_data(&vec![200; (side * side * 4) as usize]).unwrap();
            shell::data_uri(&png)
        };
        assert!(picture(&icon(96)).is_ok());
        assert!(picture(&icon(300)).is_err());
        assert!(picture("data:image/png;base64,AAAA").is_err());
        assert!(picture("").is_err());
    }
}
