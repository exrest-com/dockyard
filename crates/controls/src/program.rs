//! Który program kryje się za numerem procesu.

use std::{collections::HashMap, iter};
use windows::{
    core::PWSTR,
    Win32::{
        Foundation::CloseHandle,
        Storage::Packaging::Appx::GetApplicationUserModelId,
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
            },
            Threading::{
                OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
    },
};

/// Wbudowana przeglądarka, w której gra dźwięk Teams, WhatsAppa i wielu innych.
const WEBVIEW: &str = "msedgewebview2.exe";

#[derive(Clone, PartialEq, Debug)]
pub struct Program {
    pub exe: String,
    /// AppUserModelID aplikacji z pakietu.
    pub app_id: Option<String>,
}

/// Program, który widzi człowiek: zamiast wbudowanej przeglądarki ten, kto ją uruchomił.
pub fn of(pid: u32) -> Option<Program> {
    let found = read(pid)?;
    if !is_webview(&found.exe) {
        return Some(found);
    }
    let parents = parents();
    let mut next = pid;
    for _ in 0..8 {
        next = *parents.get(&next)?;
        match read(next) {
            Some(owner) if !is_webview(&owner.exe) => return Some(owner),
            Some(_) => {}
            None => break,
        }
    }
    Some(found)
}

/// Do kogo należy proces.
pub struct Owner {
    pub program: Program,
    /// Proces samego programu, a nie jego wbudowanej przeglądarki.
    pub itself: bool,
}

/// Wszystkie działające procesy, w które wolno zajrzeć. Jak [`of`], ale z jednym pytaniem o rodziców na wszystkie.
pub fn all() -> Vec<(u32, Owner)> {
    let parents = parents();
    let programs: HashMap<u32, Program> = parents.keys().filter_map(|id| Some((*id, read(*id)?))).collect();
    let owner = |id: u32| {
        let own = programs.get(&id)?;
        let above = || {
            let up = iter::successors(Some(id), |id| parents.get(id).copied()).skip(1).take(8);
            up.map_while(|id| programs.get(&id)).find(|program| !is_webview(&program.exe))
        };
        let host = is_webview(&own.exe).then(above).flatten();
        Some(Owner { itself: host.is_none(), program: host.unwrap_or(own).clone() })
    };
    programs.keys().filter_map(|id| Some((*id, owner(*id)?))).collect()
}

fn is_webview(exe: &str) -> bool {
    exe.rsplit('\\').next().is_some_and(|name| name.eq_ignore_ascii_case(WEBVIEW))
}

/// Plik exe procesu, bez szukania, kto go uruchomił.
pub(crate) fn exe(pid: u32) -> Option<String> {
    read(pid).map(|program| program.exe)
}

fn read(pid: u32) -> Option<Program> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let exe = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut len)
            .ok()
            .map(|_| String::from_utf16_lossy(&buffer[..len as usize]));
        let mut len = buffer.len() as u32;
        let app_id = GetApplicationUserModelId(process, &mut len, Some(PWSTR(buffer.as_mut_ptr())))
            .is_ok()
            .then(|| crate::text(&buffer));
        let _ = CloseHandle(process);
        Some(Program { exe: exe?, app_id })
    }
}

fn parents() -> HashMap<u32, u32> {
    let mut parents = HashMap::new();
    each(|entry| {
        parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
    });
    parents
}

/// Pliki działających programów, bez folderów. Jedno pytanie do Windows, więc trwa ok. milisekundy.
pub fn running() -> Vec<String> {
    let mut names = Vec::new();
    each(|entry| names.push(crate::text(&entry.szExeFile)));
    names
}

fn each(mut look: impl FnMut(&PROCESSENTRY32W)) {
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(list, &mut entry);
        while more.is_ok() {
            look(&entry);
            more = Process32NextW(list, &mut entry);
        }
        let _ = CloseHandle(list);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_own_process() {
        let own = of(std::process::id()).unwrap();
        assert!(own.exe.to_lowercase().ends_with(".exe"));
        assert_eq!(own.app_id, None);
        assert!(parents().contains_key(&std::process::id()));
        let file = own.exe.rsplit('\\').next().unwrap();
        assert!(running().iter().any(|name| name.eq_ignore_ascii_case(file)));
    }

    #[test]
    fn recognizes_webview() {
        assert!(is_webview(r"C:\Program Files\EdgeWebView\MSEdgeWebView2.exe"));
        assert!(!is_webview(r"C:\msedgewebview2.exe\inny.exe"));
    }
}
