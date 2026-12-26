//! Blokada, uśpienie, ponowne uruchomienie i wyłączenie komputera.

use serde::Deserialize;
use std::{os::windows::process::CommandExt, process::Command};
use windows::Win32::System::{
    Power::SetSuspendState,
    Shutdown::{ExitWindowsEx, LockWorkStation, EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED},
    Threading::CREATE_NO_WINDOW,
};

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Lock,
    Sleep,
    Restart,
    Shutdown,
    SignOut,
}

pub fn run(action: Action) -> Result<(), String> {
    if cfg!(test) {
        return Ok(()); // próby nie wyłączają człowiekowi komputera
    }
    match action {
        Action::Lock => unsafe { LockWorkStation() }.map_err(|e| e.message()),
        Action::Sleep if unsafe { SetSuspendState(false, false, false) } => Ok(()),
        Action::Sleep => Err(words::pick("Windows nie pozwolił uśpić komputera", "Windows did not let the computer sleep").into()),
        // Zerowy czas nie wymusza zamykania, więc programy zdążą zapytać o niezapisane pliki.
        Action::Restart => shutdown(&["/r", "/t", "0"]),
        Action::Shutdown => shutdown(&["/s", "/hybrid", "/t", "0"]),
        // Bez wymuszania, z tego samego powodu.
        Action::SignOut => unsafe { ExitWindowsEx(EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED) }.map_err(|e| e.message()),
    }
}

fn shutdown(args: &[&str]) -> Result<(), String> {
    Command::new("shutdown.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .map(drop)
        .map_err(|e| words::say!("Nie udało się: {e}", "It did not work: {e}"))
}
