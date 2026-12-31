//! Znak na przycisku Start: rząd do wyboru w Wyglądzie i pomniejszanie obrazka, który ktoś wskazał na dysku.

use super::{bits, Act};
use crate::{
    album::{self, Key},
    look::{Glass, Look},
    sign::{start_sign_in, StartMark},
    theme,
};
use canvas::{
    curve::{over, PLAIN, SPRING},
    geom::{Mat, Rect, Size},
    gfx::{Cmd, Gfx, Picture},
    node::{icon, row, Id, Node, Pack, Ring, Role},
    stage::Cx,
};
use words::pick;

/// Większego niż na pasku nikt nie zobaczy: tam ma najwyżej 24 px, więc wystarcza też na duże powiększenie ekranu.
const SIDE: u32 = 96;
const MOST: usize = 20 << 20;

const DRAWN: [(StartMark, &str); 5] = [(StartMark::Dockyard, "dockyard"), (StartMark::Windows, "windows"), (StartMark::Apple, "apple"), (StartMark::Dots, "dots"), (StartMark::Rocket, "rocket")];

fn title(mark: StartMark) -> &'static str {
    match mark {
        StartMark::Dockyard => "Dockyard",
        StartMark::Windows => pick("Okienka", "Tiles"),
        StartMark::Apple => pick("Jabłko", "Apple shape"),
        StartMark::Dots => pick("Siatka", "Grid"),
        StartMark::Rocket => pick("Rakieta", "Rocket"),
        StartMark::Own => pick("Własny obrazek", "Own picture"),
    }
}

/// Co jest wybrane w ustawieniach: nazwa znaku albo `auto`.
fn chosen(look: &Look) -> &str {
    look.sign.get("mark").and_then(|mark| mark.as_str()).unwrap_or("auto")
}

/// Obrazek człowieka, o ile jakiś zapisał. Czeka w tym samym albumie, z którego bierze go pasek.
fn own(look: &Look) -> Option<Picture> {
    let stamp = look.sign.get("stamp").map(|stamp| stamp.to_string()).unwrap_or_default();
    album::find(&Key::Own(format!("start {stamp}"))).picture()
}

/// Znak, który teraz stoi na przycisku. Gdy obrazka już nie ma, zostaje ten ze stylu.
pub fn mark(glass: Glass) -> (StartMark, Option<Picture>) {
    let look = theme::look();
    let name = chosen(&look);
    let drawn = DRAWN.iter().find(|(_, one)| *one == name).map(|(mark, _)| *mark);
    match own(&look).filter(|_| name == "own") {
        Some(picture) => (StartMark::Own, Some(picture)),
        None => (drawn.unwrap_or(StartMark::natural(glass)), None),
    }
}

/// Znaki do wyboru. Każdy rusza się pod kursorem tak jak na pasku.
pub fn signs<M: Clone + 'static>(cx: &mut Cx, id: impl Into<Id>, say: impl Fn(Act) -> M) -> Node<M> {
    let (id, look, theme) = (id.into(), theme::look(), theme::now());
    let now = chosen(&look);
    let auto = bits::button(cx, id.of("auto"), pick("Ze stylu", "From the style"), if now == "auto" { bits::Tone::Picked } else { bits::Tone::Quiet }, Some(say(Act::Mark("auto")))).h(28.0)
        .role(Role::Item(now == "auto"), pick("Ze stylu", "From the style")).tip(pick("Taki, jaki pasuje do wybranego stylu", "The one that suits the chosen style"));
    let mut tile = |at: usize, on: bool, name: &str, inside: &dyn Fn(&mut Cx, Id) -> Node<M>, act: Act| {
        let one = id.of(at);
        let near = cx.hovered(one) || on;
        let fill = cx.tint(one.of("tło"), theme.raised.fade(if near { 1.0 } else { 0.0 }), over(150.0, PLAIN));
        let edge = cx.on(one.of("wybrany"), on, over(150.0, PLAIN));
        row([inside(cx, one)]).id(one).pack(Pack::Center).size(32.0, 32.0).round(10.0).fill(fill).when(edge > 0.0, |node| node.edge(2.0, theme.accent.fade(edge))).ring(Ring::Inside(theme.focus))
            .click(say(act)).tip(name).role(Role::Item(on), name)
    };
    let mut all: Vec<_> = DRAWN.iter().enumerate().map(|(at, (mark, name))| tile(at, now == *name, title(*mark), &|cx, id| start_sign_in(cx, id, *mark, 20.0, None), Act::Mark(name))).collect();
    if let Some(picture) = own(&look) {
        all.push(tile(DRAWN.len(), now == "own", title(StartMark::Own), &|cx, id| start_sign_in(cx, id, StartMark::Own, 20.0, Some(picture.clone())), Act::Mark("own")));
    }
    let words = pick("Wybierz obrazek z dysku", "Choose a picture from the disk");
    all.push(tile(DRAWN.len() + 1, false, words, &|cx, id| {
        let hot = cx.hovered(id);
        let far = cx.on(id.of("plus"), hot, SPRING);
        icon(r#"<path d="M10 4.5v11M4.5 10h11"/>"#, 20.0).stroke(1.5).mat(Mat::turn(90.0 * far).then(&Mat::scale(1.0 + 0.1 * far, 1.0 + 0.1 * far)))
    }, Act::OwnMark));
    row([auto.margin(canvas::geom::Edges::css(0.0, 4.0, 0.0, 0.0))]).kids(all).gap(2.0).role(Role::None, pick("Ikona przycisku Start", "Start button icon"))
}

/// Obrazek z pliku pomniejszony do kwadratu z zachowaniem proporcji, jako PNG dla `start_own`. Kłopot jest gotowym zdaniem.
pub fn shrink(bytes: &[u8], gfx: &Gfx) -> Result<Vec<u8>, String> {
    let trouble = || pick("Nie udało się odczytać tego obrazka. Wybierz plik PNG, SVG, JPG albo ICO.", "The picture could not be read. Choose a PNG, SVG, JPG or ICO file.").to_owned();
    if bytes.is_empty() || bytes.len() > MOST {
        return Err(trouble());
    }
    let picture = Picture::decode(bytes, 4 * SIDE).or_else(|| gfx.vector(bytes, SIDE)).filter(|picture| picture.w > 0 && picture.h > 0).ok_or_else(trouble)?;
    let side = SIDE as f32;
    let to = Rect { x: 0.0, y: 0.0, w: side, h: side };
    gfx.picture(Size { w: side, h: side }, 1.0, &[Cmd::Picture { picture, to, round: 0.0, opacity: 1.0, cover: false }], None).map(|small| small.png()).map_err(|_| trouble())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_becomes_a_small_square_and_keeps_its_shape() {
        let gfx = Gfx::new().unwrap();
        let wide = Picture::new(300, 100, [0, 0, 255, 255].repeat(300 * 100)).png();
        let small = Picture::decode(&shrink(&wide, &gfx).unwrap(), 500).unwrap();
        let alpha = |x: u32, y: u32| small.data[((y * small.w + x) * 4 + 3) as usize];
        assert_eq!((small.w, small.h, alpha(48, 48), alpha(48, 10), alpha(48, 86)), (96, 96, 255, 0, 0));
        // Mały rośnie do całego kwadratu.
        let tiny = Picture::decode(&shrink(&Picture::new(4, 4, [9, 9, 9, 255].repeat(16)).png(), &gfx).unwrap(), 500).unwrap();
        assert_eq!((tiny.w, tiny.data[4 * (96 * 10 + 10) + 3]), (96, 255));
        let drawing = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 20"><rect width="10" height="20" fill="#00ff00"/></svg>"##;
        let small = Picture::decode(&shrink(drawing, &gfx).unwrap(), 500).unwrap();
        let pixel = |x: usize, y: usize| small.data[4 * (y * 96 + x)..][..4].to_vec();
        assert_eq!((pixel(48, 48), pixel(4, 48)[3]), (vec![0, 255, 0, 255], 0));
        assert!(shrink(b"to nie obrazek", &gfx).is_err() && shrink(b"", &gfx).is_err());
    }
}
