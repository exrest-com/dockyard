//! Ikona programu albo pliku. Zanim nadejdzie obrazek, miejsce zajmuje pierwsza litera nazwy, żeby nigdy nie było puste.

use crate::{
    album::{self, Found, Key},
    theme,
};
use canvas::{
    gfx::Picture,
    node::{blank, picture, stack, text, Id, Node},
    stage::Cx,
};
use std::{cell::RefCell, collections::HashMap};

/// Program zwykle odpowiada szybciej.
const LETTER: f64 = 250.0;
/// Po takim czasie pytamy o nieudany obrazek jeszcze raz.
const AGAIN: [f64; 2] = [700.0, 3000.0];

thread_local!(static LOST: RefCell<HashMap<Key, (usize, f64)>> = RefCell::default());

/// Nowe otwarcie okienka: o to, czego nie było, wolno zapytać od początku.
pub fn again() {
    LOST.with_borrow_mut(HashMap::clear);
}

/// Obrazek z albumu. O nieudany pyta jeszcze dwa razy.
pub fn find(cx: &mut Cx, key: &Key) -> Option<Picture> {
    let found = album::find(key);
    if found != Found::Missing {
        return found.picture();
    }
    LOST.with_borrow_mut(|lost| {
        let (tries, since) = lost.entry(key.clone()).or_insert((0, cx.now));
        let left = *since + AGAIN.get(*tries)? - cx.now;
        if left > 0.0 {
            cx.later(left);
            return None;
        }
        (*tries, *since) = (*tries + 1, cx.now);
        album::retry(key);
        album::find(key).picture()
    })
}

pub fn first(name: &str) -> String {
    name.trim().chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default()
}

/// `id` ma być tylko tej ikony, a `letter` to wielkość litery, która ją zastępuje.
pub fn icon<M: 'static>(cx: &mut Cx, id: Id, target: &str, name: &str, side: f32, letter: f32) -> Node<M> {
    let age = cx.age(id.of("wiek"));
    if let Some(image) = find(cx, &Key::Icon(target.to_owned())) {
        return picture(image, side, side);
    }
    if age < LETTER {
        cx.later(LETTER - age);
        return blank().size(side, side);
    }
    stack([text(first(name)).font(letter, 600)]).size(side, side).round(side * 0.25).fill(theme::now().raised)
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{geom::Size, gfx::Gfx};
    use std::rc::Rc;

    #[test]
    fn a_lost_icon_is_asked_for_twice_more() {
        let mut cx = Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 10.0, h: 10.0 }, 1.0);
        let asked = Rc::new(RefCell::new(0));
        let count = asked.clone();
        album::asks(move |_| *count.borrow_mut() += 1);
        let key = Key::Icon("zguba".into());
        let mut look = |now: f64| {
            cx.motion.begin(now);
            assert!(find(&mut cx, &key).is_none());
            album::put(key.clone(), None);
            cx.motion.end()
        };
        look(0.0);
        assert_eq!(look(10.0), Some(710.0));
        look(720.0);
        look(730.0);
        look(4000.0);
        assert_eq!((look(4001.0), look(9000.0)), (None, None));
        assert_eq!(*asked.borrow(), 3);
    }
}
