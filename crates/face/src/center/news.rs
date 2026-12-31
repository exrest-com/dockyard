//! „Co nowego”: opisy wydań. Tekst przychodzi z GitHuba, więc zawsze jest tylko tekstem.

use super::bits;
use crate::{theme, time::{self, Local}};
use canvas::{
    curve::{over, EASE},
    geom::{Edges, Mat},
    node::{blank, column, icon, row, text, Id, Node, Ring, Role},
    stage::Cx,
};
use serde::Deserialize;
use words::{pick, say};

/// Opis jednego wydania. Bez wersji to zmiany, które już są, choć nie mają jeszcze wydania.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Past {
    pub version: Option<String>,
    pub notes: String,
    pub when: String,
}

/// Wydanie, które czeka, i te pominięte po drodze, od najnowszego.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct News {
    pub version: String,
    pub notes: String,
    pub when: String,
    pub older: Vec<Past>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Piece {
    Item(String),
    Text(String),
}

/// Punkty „- ” zamieniają się w listę, reszta w akapity. Dłuższy punkt ciągnie się w wierszach z wcięciem.
pub fn pieces(words: &str) -> Vec<Piece> {
    let mut all = Vec::new();
    for line in words.lines() {
        let trimmed = line.trim();
        if let Some(item) = line.strip_prefix("- ").or(line.strip_prefix("* ")) {
            all.push(Piece::Item(item.trim().into()));
        } else if trimmed.is_empty() {
        } else if let (true, Some(Piece::Item(last))) = (line.starts_with(char::is_whitespace), all.last_mut()) {
            last.push(' ');
            last.push_str(trimmed);
        } else {
            let bare = line.trim_start_matches('#');
            let title = bare.len() < line.len() && bare.starts_with(' ');
            all.push(Piece::Text(if title { bare.trim() } else { trimmed }.into()));
        }
    }
    all
}

/// Nagłówek i opis jednego wydania.
#[derive(Clone, PartialEq, Debug)]
pub struct Story {
    pub title: String,
    pub body: Vec<Piece>,
}

fn story(past: &Past, title: Option<String>, offset: i64) -> Story {
    let day = time::read(&past.when).map(|at| Local::new(at, offset)).map(|day| format!("{} {}", day.date(), day.year));
    let title = title.unwrap_or_else(|| {
        let version = past.version.as_deref().unwrap_or_default();
        say!("Wersja {version}", "Version {version}")
    });
    let body = pieces(&past.notes);
    let body = if body.is_empty() { vec![Piece::Text(pick("Bez opisu zmian.", "No description of the changes.").into())] } else { body };
    Story { title: [Some(title), day].into_iter().flatten().collect::<Vec<_>>().join(", "), body }
}

/// Co wejdzie z aktualizacją, a pod tym to, co już jest. Starsze wydania są osobno, bo się je zwija.
pub fn stories(news: Option<&News>, ours: &str, kept: &[Past], offset: i64) -> (Vec<Story>, Vec<Story>) {
    let have = say!("Masz wersję {ours}", "You have version {ours}");
    let mut now = Vec::new();
    if let Some(news) = news {
        now.push(story(&Past { version: Some(news.version.clone()), notes: news.notes.clone(), when: news.when.clone() }, None, offset));
        now.extend(news.older.iter().map(|past| story(past, None, offset)));
    }
    let named = |past: &&Past| past.version.as_deref().is_some_and(|version| !version.is_empty());
    for past in kept.iter().filter(|past| !named(past) || past.version.as_deref() == Some(ours)) {
        let title = if named(&past) { have.clone() } else { pick("Masz też zmiany sprzed następnego wydania", "You also have changes from before the next release").into() };
        now.push(story(past, Some(title), offset));
    }
    let before: Vec<_> = kept.iter().filter(|past| named(past) && past.version.as_deref() != Some(ours)).map(|past| story(past, None, offset)).collect();
    if now.is_empty() && before.is_empty() {
        now.push(story(&Past::default(), Some(have), offset));
    }
    (now, before)
}

/// Guzik, który rozwija starsze wydania.
pub const OLDER: &str = "wcześniejsze wersje";

/// `more`: czy starsze są rozwinięte, a `turn` je rozwija i zwija.
pub fn node<M: Clone + 'static>(cx: &mut Cx, (now, before): &(Vec<Story>, Vec<Story>), more: bool, turn: M) -> Node<M> {
    let mut all: Vec<_> = now.iter().enumerate().flat_map(|(at, one)| written(one, at == 0)).collect();
    if !before.is_empty() {
        let (id, theme) = (Id::from(OLDER), theme::now());
        let far = cx.on(id.of("strzałka"), more, over(180.0, EASE));
        let hot = cx.hovered(id);
        let fill = bits::warm(cx, id, theme.raised.alpha(0.0), theme.raised);
        let words = pick("Wcześniejsze wersje", "Earlier versions");
        let sign = icon(r#"<svg viewBox="0 0 8 8" fill="currentColor" stroke="none"><path d="M1.500 .8 6.800 4 1.500 7.200Z"/></svg>"#, 8.0).mat(Mat::turn(90.0 * far));
        all.push(row([row([sign, text(words).font(12.5, 400).line(18.0)]).gap(5.0).pad(Edges::css(3.0, 10.0, 3.0, 6.0)).round(10.0).fill(fill).ink(if hot { theme.text } else { theme.muted }).id(id).ring(Ring::Usual).click(turn).role(Role::Button, words)]).margin(Edges::css(10.0, 0.0, 2.0, 0.0)));
        if more {
            all.extend(before.iter().flat_map(|one| written(one, false)));
        }
    }
    column(all)
}

fn written<M: 'static>(one: &Story, first: bool) -> Vec<Node<M>> {
    let theme = theme::now();
    let body = |words: &str| text(words).font(12.5, 400).line(18.0).lines(0).ink(theme.muted);
    let mut all = vec![text(one.title.clone()).font(12.5, 600).line(16.0).lines(0).margin(Edges::css(if first { 4.0 } else { 12.0 }, 0.0, 5.0, 0.0)).role(Role::Heading, one.title.clone())];
    for (at, piece) in one.body.iter().enumerate() {
        all.push(match piece {
            Piece::Text(words) => body(words).margin(Edges::css(0.0, 0.0, 6.0, 0.0)),
            Piece::Item(words) => {
                let last = !matches!(one.body.get(at + 1), Some(Piece::Item(_)));
                let dot = blank().size(5.0, 5.0).round(2.5).fill(theme.accent).at(2.0, 7.0);
                row([body(words).flex()]).pad(Edges::css(0.0, 0.0, 0.0, 14.0)).kid(dot).margin(Edges::css(0.0, 0.0, if last { 10.0 } else { 4.0 }, 0.0))
            }
        });
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn past(version: Option<&str>, notes: &str, when: &str) -> Past {
        Past { version: version.map(Into::into), notes: notes.into(), when: when.into() }
    }
    fn titles(all: &[Story]) -> Vec<&str> {
        all.iter().map(|one| one.title.as_str()).collect()
    }

    #[test]
    fn points_make_a_list_and_a_long_one_stays_one_point() {
        let item = |words: &str| Piece::Item(words.into());
        let words = |words: &str| Piece::Text(words.into());
        assert_eq!(pieces("## Nowe\r\n\r\n- Pierwszy,\r\n  który trwa\r\n* Drugi <b>gruby</b>\n\nKoniec\n#bez spacji"), [words("Nowe"), item("Pierwszy, który trwa"), item("Drugi <b>gruby</b>"), words("Koniec"), words("#bez spacji")]);
    }

    #[test]
    fn what_comes_stands_first_then_what_is_here_and_the_rest_is_folded() {
        let news = News { version: "0.4.0".into(), notes: "- Coś".into(), when: "2026-12-25T10:00:00Z".into(), older: vec![past(Some("0.3.0"), "", "")] };
        let kept = [past(None, "- Bez wydania", ""), past(Some("0.1.0"), "Pierwsze", ""), past(Some("0.0.9"), "- Próba", "")];
        let (now, before) = stories(Some(&news), "0.1.0", &kept, 60);
        assert_eq!(titles(&now), ["Wersja 0.4.0, 25 grudnia 2026", "Wersja 0.3.0", "Masz też zmiany sprzed następnego wydania", "Masz wersję 0.1.0"]);
        assert_eq!(titles(&before), ["Wersja 0.0.9"]);
        assert_eq!(now[1].body, [Piece::Text("Bez opisu zmian.".into())]);
        assert_eq!(titles(&stories(None, "0.1.0", &[], 60).0), ["Masz wersję 0.1.0"]);
    }
}
