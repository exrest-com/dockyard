//! Tapeta pod paskiem, z której interfejs robi rozmyte szkło.
//!
//! Systemowe rozmycie obejmuje całe prostokątne okno, a nasze mają przezroczyste marginesy.
//! Za paskiem i tak widać wyłącznie tapetę, więc rozmywamy ją sami.

use crate::{shell, win};
use serde::Serialize;
use std::{fs, time::SystemTime};
use windows::{
    core::{Result, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{HWND, RECT},
        System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL},
        UI::Shell::{DesktopWallpaper, IDesktopWallpaper, DWPOS_STRETCH},
    },
};

#[derive(Serialize, Default)]
pub struct Backdrop {
    image: Option<String>,
    stretch: bool,
}

/// Po czym poznajemy, że tapeta się zmieniła.
#[derive(PartialEq, Default)]
pub struct Signature(Vec<(String, Option<SystemTime>)>);

fn take(raw: PWSTR) -> String {
    unsafe {
        let text = String::from_utf16_lossy(raw.as_wide());
        CoTaskMemFree(Some(raw.0 as _));
        text
    }
}

fn open() -> Result<IDesktopWallpaper> {
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
}

/// Identyfikatory i prostokąty podłączonych monitorów.
fn monitors(wallpaper: &IDesktopWallpaper) -> Vec<(HSTRING, RECT)> {
    unsafe {
        let count = wallpaper.GetMonitorDevicePathCount().unwrap_or(0);
        (0..count)
            .filter_map(|i| {
                let id = HSTRING::from(take(wallpaper.GetMonitorDevicePathAt(i).ok()?));
                let rect = wallpaper.GetMonitorRECT(PCWSTR(id.as_ptr())).ok()?;
                Some((id, rect))
            })
            .collect()
    }
}

fn path_for(wallpaper: &IDesktopWallpaper, id: &HSTRING) -> Option<String> {
    let raw = unsafe { wallpaper.GetWallpaper(PCWSTR(id.as_ptr())) }.ok()?;
    Some(take(raw)).filter(|path| !path.is_empty())
}

/// Wymaga COM na bieżącym wątku.
pub fn signature() -> Signature {
    let Ok(wallpaper) = open() else { return Signature::default() };
    let paths = monitors(&wallpaper).into_iter().filter_map(|(id, _)| path_for(&wallpaper, &id));
    Signature(paths.map(|p| (p.clone(), fs::metadata(p).and_then(|m| m.modified()).ok())).collect())
}

/// Pomniejszona tapeta monitora, na którym leży okno. Brak obrazu oznacza jednolity kolor.
pub fn read(hwnd: HWND) -> Backdrop {
    let _com = shell::Com::new();
    let find = || {
        let wallpaper = open().ok()?;
        let screen = win::screen_of(hwnd)?;
        let (id, _) = monitors(&wallpaper).into_iter().find(|(_, r)| *r == screen.monitor)?;
        let png = shell::thumbnail_png(&path_for(&wallpaper, &id)?).ok()?;
        let stretch = unsafe { wallpaper.GetPosition() }.is_ok_and(|p| p == DWPOS_STRETCH);
        Some(Backdrop { image: Some(shell::data_uri(&png)), stretch })
    };
    find().unwrap_or_default()
}
