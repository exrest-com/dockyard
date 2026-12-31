//! Obrazki, które przychodzą z programu: ikony, okładki, zdjęcia kont. Widok pyta o obrazek w każdej klatce. Gdy go jeszcze nie ma,
//! program dostaje prośbę, wczytuje go w innym wątku i odkłada tutaj. Wszystkie okna są w jednym wątku, więc album też jest jeden.

use canvas::gfx::Picture;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Key {
    /// Ikona programu, pliku albo folderu, taka jak w Windows.
    Icon(String),
    /// Okładka utworu.
    Cover(String),
    /// Zdjęcie konta albo organizacji.
    Face(String),
    /// Obrazek wybrany przez człowieka.
    Own(String),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Found {
    Here(Picture),
    /// Program już go szuka.
    Soon,
    /// Nie da się go wczytać.
    Missing,
}

impl Found {
    pub fn picture(self) -> Option<Picture> {
        match self {
            Found::Here(picture) => Some(picture),
            _ => None,
        }
    }
}

type Ask = Rc<dyn Fn(Key)>;

#[derive(Default)]
struct Album {
    pages: HashMap<Key, (Found, u64)>,
    /// Rośnie z każdym pytaniem, więc widać, o co dawno nikt nie pytał.
    turn: u64,
    size: usize,
    ask: Option<Ask>,
}

/// Tyle bajtów wystarcza na ikony wszystkich programów z obu pasków i kilkadziesiąt okładek. Najdawniej oglądane znikają pierwsze.
const MOST: usize = 24 << 20;

thread_local!(static ALBUM: RefCell<Album> = RefCell::default());

/// Kto wczytuje obrazki. Bez niego, jak w próbach, każdy nieznany po prostu nie nadchodzi.
pub fn asks(ask: impl Fn(Key) + 'static) {
    ALBUM.with_borrow_mut(|album| album.ask = Some(Rc::new(ask)));
}

pub fn find(key: &Key) -> Found {
    let (found, ask) = ALBUM.with_borrow_mut(|album| {
        album.turn += 1;
        let turn = album.turn;
        if let Some((found, seen)) = album.pages.get_mut(key) {
            *seen = turn;
            return (found.clone(), None);
        }
        album.pages.insert(key.clone(), (Found::Soon, turn));
        (Found::Soon, album.ask.clone())
    });
    if let Some(ask) = ask {
        ask(key.clone());
    }
    found
}

/// Obrazek nadszedł albo wiadomo, że go nie będzie.
pub fn put(key: Key, picture: Option<Picture>) {
    ALBUM.with_borrow_mut(|album| {
        album.turn += 1;
        let turn = album.turn;
        album.size += picture.as_ref().map_or(0, |picture| picture.data.len());
        let old = album.pages.insert(key, (picture.map_or(Found::Missing, Found::Here), turn));
        album.size -= weight(old.as_ref());
        while album.size > MOST {
            let Some(last) = album.pages.iter().filter(|(_, page)| weight(Some(page)) > 0).min_by_key(|(_, page)| page.1).map(|(key, _)| key.clone()) else { break };
            album.size -= weight(album.pages.remove(&last).as_ref());
        }
    });
}

/// Następne pytanie wczyta obrazek od nowa, na przykład po zmianie ikony. Dopóki nie nadejdzie, widać brak.
pub fn forget(key: &Key) {
    ALBUM.with_borrow_mut(|album| album.size -= weight(album.pages.remove(key).as_ref()));
}

/// Obrazek, którego wcześniej nie było, może już być.
pub fn retry(key: &Key) {
    ALBUM.with_borrow_mut(|album| {
        if album.pages.get(key).is_some_and(|page| page.0 == Found::Missing) {
            album.pages.remove(key);
        }
    });
}

fn weight(page: Option<&(Found, u64)>) -> usize {
    match page {
        Some((Found::Here(picture), _)) => picture.data.len(),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(side: u32) -> Picture {
        Picture::new(side, side, vec![0; (side * side * 4) as usize])
    }

    #[test]
    fn a_picture_is_asked_for_once() {
        let asked = Rc::new(RefCell::new(Vec::new()));
        let list = asked.clone();
        asks(move |key| list.borrow_mut().push(key));
        let key = Key::Cover("a".into());
        assert_eq!((find(&key), find(&key)), (Found::Soon, Found::Soon));
        assert_eq!(asked.borrow().len(), 1);
        put(key.clone(), None);
        assert_eq!(find(&key), Found::Missing);
        retry(&key);
        assert_eq!(find(&key), Found::Soon);
        put(key.clone(), Some(square(2)));
        retry(&key);
        assert!(find(&key).picture().is_some());
        assert_eq!(asked.borrow().len(), 2);
    }

    #[test]
    fn the_longest_unseen_leaves_first() {
        let big = |name: &str| Key::Own(name.into());
        for name in ["a", "b", "c"] {
            put(big(name), Some(square(1500)));
            find(&big("a"));
        }
        assert!(find(&big("a")).picture().is_some() && find(&big("c")).picture().is_some());
        assert_eq!(find(&big("b")), Found::Soon);
    }
}
