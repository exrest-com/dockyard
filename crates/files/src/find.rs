//! Szukanie po nazwie w folderze i wszystkim, co w nim leży.

use crate::{com::Com, list::{self, Entry}, path, places, BIN, COMPUTER, RECENT};
use std::{
    collections::VecDeque,
    fs, mem,
    time::{Duration, Instant},
};

const LIMIT: usize = 500;
const TIME: Duration = Duration::from_secs(8);
/// Pierwsze trafienia mają być widoczne od razu, a nie dopiero po przejrzeniu całego dysku.
const BATCH: usize = 50;
const BREATH: Duration = Duration::from_millis(100);

/// Oddaje trafienia partiami, od najpłytszych. `found` zwraca `false`, gdy nikt już na nie nie czeka; dlatego przy długiej
/// ciszy dostaje pustą partię. Wynik mówi, czy przejrzeliśmy wszystko (`true`), czy skończył się czas albo miejsce na trafienia.
pub fn find(folder: &str, query: &str, hidden: bool, found: &mut dyn FnMut(Vec<Entry>) -> bool) -> bool {
    let _com = Com::new();
    let words: Vec<String> = fold(query).split_whitespace().map(str::to_owned).collect();
    if words.is_empty() {
        return true;
    }
    let fits = |name: &str| {
        let name = fold(name);
        words.iter().all(|word| name.contains(word.as_str()))
    };
    let mut left: VecDeque<String> = match folder {
        // Tu leżą same pliki z różnych miejsc, więc wystarczy przejrzeć listę.
        RECENT | BIN => {
            let mut hits = list::list(folder).map(|listing| listing.entries).unwrap_or_default();
            hits.retain(|entry| fits(&entry.name) && (hidden || !entry.hidden));
            let all = hits.len() <= LIMIT;
            hits.truncate(LIMIT);
            return hits.is_empty() || found(hits) && all;
        }
        COMPUTER => places::drives().into_iter().filter(|drive| drive.kind == places::DriveKind::Fixed).map(|drive| drive.path).collect(),
        _ => path::normal(folder).into_iter().collect(),
    };

    let start = Instant::now();
    let (mut batch, mut told, mut count) = (Vec::new(), start, 0);
    while let Some(folder) = left.pop_front() {
        // Same puste foldery nie dochodzą do sprawdzenia niżej.
        if start.elapsed() >= TIME {
            let _ = batch.is_empty() || found(batch);
            return false;
        }
        // Folder bez dostępu po prostu pomijamy.
        for entry in fs::read_dir(path::raw(&folder)).into_iter().flatten().flatten() {
            let Ok(about) = entry.metadata() else { continue };
            let name = entry.file_name().to_string_lossy().into_owned();
            let shown = list::shown(&about, hidden);
            if shown && fits(&name) {
                batch.push(list::entry(path::join(&folder, &name), &name, &about, Some(folder.clone())));
                count += 1;
            }
            // Dowiązanie prowadzi gdzie indziej, czasem w kółko.
            if shown && list::is_folder(&about) && !about.file_type().is_symlink() {
                left.push_back(path::join(&folder, &name));
            }
            if batch.len() >= BATCH || told.elapsed() >= BREATH && !batch.is_empty() || told.elapsed() >= BREATH * 5 {
                told = Instant::now();
                if !found(mem::take(&mut batch)) {
                    return false;
                }
            }
            if count >= LIMIT || start.elapsed() >= TIME {
                if !batch.is_empty() {
                    found(batch);
                }
                return false;
            }
        }
    }
    batch.is_empty() || found(batch)
}

/// Małe litery bez ogonków i kresek, żeby „zolw” znalazł „Żółw”.
fn fold(text: &str) -> String {
    let plain = |c: char| match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ì'..='ï' | 'ĩ' | 'ī' | 'į' | 'ı' => 'i',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => 's',
        'ţ' | 'ť' | 'ț' => 't',
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        other => other,
    };
    // Pliki z Maca mają ogonki jako osobne znaki.
    text.chars().flat_map(char::to_lowercase).filter(|c| !('\u{300}'..='\u{36f}').contains(c)).map(plain).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temp::Temp;
    use std::process::Command;

    fn all(folder: &str, query: &str, hidden: bool) -> (Vec<String>, bool) {
        let mut names = Vec::new();
        let complete = find(folder, query, hidden, &mut |batch| {
            names.extend(batch.into_iter().map(|entry| entry.path));
            true
        });
        (names, complete)
    }

    #[test]
    fn letters_without_tails() {
        assert_eq!(fold("ZAŻÓŁĆ Gęślą JAŹŃ Ünal"), "zazolc gesla jazn unal");
        assert_eq!(fold("z\u{307}o\u{301}łw"), "zolw");
    }

    #[test]
    fn shallow_first_and_every_word() {
        let temp = Temp::new("szukanie");
        let deep = temp.file(r"a\b\c\Umowa najmu Żółw.pdf", "");
        let shallow = temp.file("żółw UMOWA.txt", "");
        temp.file(r"a\umowa.txt", "");
        temp.file(r"a\żółw.txt", "");
        let folder = temp.folder(r"a\umowy zolwia");
        assert_eq!(all(&temp.0, "  zolw umow ", false), (vec![shallow, folder, deep], true));
        assert_eq!(all(&temp.0, "brak", false), (vec![], true));
        assert_eq!(all(&temp.0, " ", false), (vec![], true));
        assert_eq!(all(&temp.at("nie ma"), "a", false), (vec![], true));
    }

    #[test]
    fn links_and_hidden_folders_are_left_alone() {
        let temp = Temp::new("pętla");
        let inside = temp.file(r"ukryty\cel.txt", "");
        assert!(Command::new("attrib").args(["+h", &temp.at("ukryty")]).status().unwrap().success());
        assert!(Command::new("cmd").args(["/c", "mklink", "/J", &temp.at("pętla"), &temp.0]).output().unwrap().status.success());
        assert_eq!(all(&temp.0, "cel", false), (vec![], true));
        assert_eq!(all(&temp.0, "cel", true), (vec![inside], true));
        assert_eq!(all(&temp.0, "petla", false).0, vec![temp.at("pętla")]);
    }

    #[test]
    fn stops_at_the_limit_and_when_nobody_waits() {
        let temp = Temp::new("limit");
        for i in 0..LIMIT + 100 {
            temp.file(&format!("plik {i}.txt"), "");
        }
        let (names, complete) = all(&temp.0, "plik", false);
        assert_eq!((names.len(), complete), (LIMIT, false));
        let mut batches = 0;
        assert!(!find(&temp.0, "plik", false, &mut |_| {
            batches += 1;
            false
        }));
        assert_eq!(batches, 1);
    }
}
