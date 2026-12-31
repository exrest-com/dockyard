//! Okno, z którego przyszło polecenie. Dzięki niemu polecenie wie, na którym monitorze coś otworzyć i do kogo wrócić.

use crate::{faces, win::{self, Screen}};
use tauri::AppHandle;
use windows::Win32::Foundation::HWND;

#[derive(Clone)]
pub struct Pane {
    app: AppHandle,
    label: String,
    hwnd: isize,
}

impl Pane {
    /// Okno o tej etykiecie, o ile już jest.
    pub fn of(app: &AppHandle, label: &str) -> Option<Self> {
        let hwnd = faces::hwnd(app, label)?;
        Some(Pane { app: app.clone(), label: label.into(), hwnd: hwnd.0 as isize })
    }

    pub fn app(&self) -> &AppHandle {
        &self.app
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn hwnd(&self) -> HWND {
        HWND(self.hwnd as _)
    }

    /// Monitor, na którym stoi.
    pub fn screen(&self) -> Option<Screen> {
        win::screen_of(self.hwnd())
    }

    /// Lewy górny róg w pikselach ekranu.
    pub fn corner(&self) -> Option<(i32, i32)> {
        win::rect(self.hwnd()).map(|rect| (rect.left, rect.top))
    }
}
