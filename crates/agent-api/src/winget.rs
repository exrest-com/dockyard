//! Programy postawione przez winget. Działający program ma PATH sprzed instalacji, więc świeżo zainstalowanych
//! szukamy tam, gdzie winget je kładzie.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

/// `name.exe` z pakietu `id`: skrót winget albo plik w folderze pakietu.
pub fn find(id: &str, name: &str) -> Option<PathBuf> {
    find_from(&PathBuf::from(env::var_os("LOCALAPPDATA")?), id, name)
}

/// To samo, gdy folder `%LOCALAPPDATA%` jest już znany.
pub fn find_from(local: &Path, id: &str, name: &str) -> Option<PathBuf> {
    find_in(&local.join(r"Microsoft\WinGet"), id, name)
}

fn find_in(home: &Path, id: &str, name: &str) -> Option<PathBuf> {
    let link = home.join("Links").join(format!("{name}.exe"));
    if link.is_file() {
        return Some(link);
    }
    let packages = fs::read_dir(home.join("Packages")).ok()?.flatten();
    let folders = packages.filter(|entry| entry.file_name().to_string_lossy().strip_prefix(id).is_some_and(|rest| rest.starts_with('_')));
    folders.map(|entry| entry.path()).find_map(|folder| in_folder(&folder, name))
}

/// W archiwum plik bywa nazwany razem z procesorem: `codex-x86_64-pc-windows-msvc.exe`.
fn in_folder(folder: &Path, name: &str) -> Option<PathBuf> {
    let exact = folder.join(format!("{name}.exe"));
    if exact.is_file() {
        return Some(exact);
    }
    let long = [format!("{name}-x86_64"), format!("{name}-aarch64")];
    let fits = |path: &PathBuf| {
        let file = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        file.ends_with(".exe") && long.iter().any(|start| file.starts_with(start.as_str()))
    };
    fs::read_dir(folder).ok()?.flatten().map(|entry| entry.path()).find(fits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_package_is_found_with_and_without_a_link() {
        let home = env::temp_dir().join(format!("dockyard-winget-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let put = |path: &str| {
            let path = home.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "").unwrap();
            path
        };
        assert_eq!(find_in(&home, "OpenAI.Codex", "codex"), None);
        put(r"Packages\OpenAI.CodexOther_x\codex.exe");
        put(r"Packages\OpenAI.Codex_x\codex-command-runner.exe");
        assert_eq!(find_in(&home, "OpenAI.Codex", "codex"), None);
        let long = put(r"Packages\OpenAI.Codex_x\codex-x86_64-pc-windows-msvc.exe");
        assert_eq!(find_in(&home, "OpenAI.Codex", "codex"), Some(long));
        let link = put(r"Links\codex.exe");
        assert_eq!(find_in(&home, "OpenAI.Codex", "codex"), Some(link));
        fs::remove_dir_all(&home).unwrap();
    }
}
