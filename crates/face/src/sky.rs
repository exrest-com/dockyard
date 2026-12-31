//! Pogoda: rysunki, które ruszają się same, i słowa o niej.
//!
//! Rysunki składają się z kawałków (`Piece`) liczonych z czasu: każdy ruch to funkcja czasu, więc nie trzeba go nigdzie
//! trzymać. Obrazek stoi, gdy nikt go nie widzi albo gdy człowiek wyłączył animacje.

mod scene;

use crate::theme::{self, Theme};
pub use scene::scene;
use canvas::{
    color::Color,
    curve::{keys, Curve, BOTH},
    geom::{pt, rect, Mat, Point, Rect},
    gfx::{pen, Cmd, Paint, Shape},
    node::{draw, Id, Node},
    stage::Cx,
    svg::Path,
};
use serde::{Deserialize, Deserializer, Serialize};
use std::rc::Rc;

/// Rysunek jest zawsze w tych jednostkach: 24 × 24.
const VIEW: f32 = 24.0;
/// Procent z przesunięć w arkuszu, przeliczony na jednostki rysunku.
const PCT: f32 = VIEW / 100.0;

/* ---- dane z usługi pogody (kształt jak w src/weather.rs) ---- */

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Place {
    pub name: String,
    pub region: String,
    pub latitude: f64,
    pub longitude: f64,
    pub auto: bool,
}

/// Stopnie i wiatr. Prognoza przychodzi zawsze w Celsjuszach i km/h.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    #[default]
    Celsius,
    Fahrenheit,
}

/// Co stoi na pasku obok stopni. Klucze jak `Beside` w src/weather.rs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Beside {
    Nothing,
    #[default]
    Text,
    Feels,
    Place,
    Range,
    Rain,
}

fn usual<'de, D: Deserializer<'de>, T: serde::de::DeserializeOwned + Default>(from: D) -> Result<T, D::Error> {
    let value = serde_json::Value::deserialize(from)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// Ustawienia pogody. Zepsute pole wraca do domyślnego, reszta zostaje.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Options {
    #[serde(deserialize_with = "usual")]
    pub unit: Unit,
    #[serde(deserialize_with = "usual")]
    pub beside: Beside,
    pub details: bool,
    pub hours: bool,
    pub days: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { unit: Unit::default(), beside: Beside::default(), details: true, hours: true, days: true }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Current {
    pub temperature_2m: f64,
    pub apparent_temperature: f64,
    pub weather_code: i64,
    /// Open-Meteo podaje 1 albo 0.
    pub is_day: i64,
    pub wind_speed_10m: f64,
    pub relative_humidity_2m: i64,
}

/// Najbliższe godziny; `time` to „2026-12-25T10:00” na zegarze miejsca.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Hourly {
    pub time: Vec<String>,
    pub weather_code: Vec<i64>,
    pub is_day: Vec<i64>,
    pub temperature_2m: Vec<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Daily {
    /// „2026-12-25”.
    pub time: Vec<String>,
    pub weather_code: Vec<i64>,
    pub temperature_2m_min: Vec<f64>,
    pub temperature_2m_max: Vec<f64>,
    pub precipitation_probability_max: Vec<Option<f64>>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Forecast {
    pub current: Current,
    #[serde(default)]
    pub hourly: Hourly,
    #[serde(default)]
    pub daily: Daily,
}

/// Odpowiedź komendy `weather`: miejsce, ustawienia i prognoza (gdy jest).
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Weather {
    /// Bez wybranego miejsca program daje `null`, a tu jest wtedy puste.
    #[serde(default, deserialize_with = "usual")]
    pub place: Place,
    #[serde(default)]
    pub show_place: bool,
    #[serde(default)]
    pub options: Options,
    pub data: Option<Forecast>,
}

/* ---- słowa ---- */

/// Rodzaj nieba.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Clear,
    Partly,
    Cloudy,
    Fog,
    Rain,
    Snow,
    Storm,
}

/// Co za oknem: rodzaj, siła opadu (0 bez opadu, 1–3) i nazwa.
#[derive(Clone, Debug, PartialEq)]
pub struct Sight {
    pub kind: Kind,
    pub force: u8,
    pub text: String,
}

/// Kody WMO: kod, rodzaj nieba, siła i nazwa.
fn table(code: i64) -> (Kind, u8, String) {
    use Kind::*;
    let (kind, force, text) = match code {
        0 => (Clear, 0, words::pick("Bezchmurnie", "Clear")),
        1 => (Partly, 0, words::pick("Pogodnie", "Fair")),
        2 => (Partly, 0, words::pick("Częściowe zachmurzenie", "Partly cloudy")),
        3 => (Cloudy, 0, words::pick("Pochmurno", "Cloudy")),
        45 | 48 => (Fog, 0, words::pick("Mgła", "Fog")),
        51 | 53 | 55 => (Rain, 1, words::pick("Mżawka", "Drizzle")),
        56 | 57 | 66 | 67 => (Rain, 2, words::pick("Marznący deszcz", "Freezing rain")),
        61 => (Rain, 1, words::pick("Słaby deszcz", "Light rain")),
        63 => (Rain, 2, words::pick("Deszcz", "Rain")),
        65 => (Rain, 3, words::pick("Ulewny deszcz", "Heavy rain")),
        71 => (Snow, 1, words::pick("Słaby śnieg", "Light snow")),
        73 => (Snow, 2, words::pick("Śnieg", "Snow")),
        75 | 77 => (Snow, 3, words::pick("Intensywny śnieg", "Heavy snow")),
        80..=82 => (Rain, 2, words::pick("Przelotny deszcz", "Showers")),
        85 | 86 => (Snow, 2, words::pick("Przelotny śnieg", "Snow showers")),
        95 => (Storm, 3, words::pick("Burza", "Storm")),
        96 | 99 => (Storm, 3, words::pick("Burza z gradem", "Storm with hail")),
        _ => (Cloudy, 0, words::pick("Brak opisu", "No description")),
    };
    (kind, force, text.to_owned())
}

/// Rodzaj nieba, siła i nazwa dla kodu pogody. Nieznany kod to pochmurno z „Brak opisu”.
pub fn describe(code: i64) -> Sight {
    let (kind, force, text) = table(code);
    Sight { kind, force, text }
}

/// Prawdziwy minus zamiast łącznika i bez „−0”. Zaokrągla jak `Math.round` w JS.
pub fn degrees(value: f64, fahrenheit: bool) -> String {
    let shown = if fahrenheit { value * 1.8 + 32.0 } else { value };
    let whole = (shown + 0.5).floor() as i64;
    format!("{}°", whole).replace('-', "−")
}

pub fn wind(value: f64, fahrenheit: bool) -> String {
    if fahrenheit {
        format!("{} mph", ((value / 1.609344) + 0.5).floor() as i64)
    } else {
        format!("{} km/h", (value + 0.5).floor() as i64)
    }
}

/// Co może stać obok stopni. Czego serwis nie podał, tego nie ma.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub text: String,
    pub feels: String,
    pub place: String,
    pub range: Option<String>,
    pub rain: Option<String>,
}

pub fn facts(weather: &Weather) -> Option<Facts> {
    let data = weather.data.as_ref()?;
    let now = &data.current;
    let fahrenheit = weather.options.unit == Unit::Fahrenheit;
    let deg = |value: f64| degrees(value, fahrenheit);
    let low = data.daily.temperature_2m_min.first().copied();
    let high = data.daily.temperature_2m_max.first().copied();
    let rain = data.daily.precipitation_probability_max.first().copied().flatten();
    Some(Facts {
        text: describe(now.weather_code).text,
        feels: words::say!("Odczuwalna {}", "Feels like {}", deg(now.apparent_temperature)),
        place: weather.place.name.clone(),
        range: match (low, high) {
            (Some(low), Some(high)) => Some(words::say!("od {} do {}", "{} to {}", deg(low), deg(high))),
            _ => None,
        },
        rain: rain.map(|rain| words::say!("Opady {}%", "Rain {}%", rain)),
    })
}

/// Napis obok stopni. `Nothing` to celowo pusty, a brakującą liczbę zastępuje opis.
pub fn beside(weather: &Weather) -> String {
    let Some(known) = facts(weather) else { return String::new() };
    let pick = match weather.options.beside {
        Beside::Nothing => return String::new(),
        Beside::Text => Some(known.text.clone()),
        Beside::Feels => Some(known.feels.clone()),
        Beside::Place => Some(known.place.clone()),
        Beside::Range => known.range.clone(),
        Beside::Rain => known.rain.clone(),
    };
    pick.unwrap_or(known.text)
}

/// Dymek widgetu na pasku: nazwa miejsca, jeśli ma być, stopnie i opis,
/// potem odczuwalna, a na końcu dzisiejsze „od–do” i opady.
pub fn tooltip(weather: &Weather) -> String {
    let Some(known) = facts(weather) else { return String::new() };
    let data = weather.data.as_ref().expect("prognoza jest, skoro są słowa");
    let fahrenheit = weather.options.unit == Unit::Fahrenheit;
    let signed = weather.show_place || weather.options.beside == Beside::Place;
    let head = format!(
        "{}{}, {}",
        if signed { format!("{}: ", weather.place.name) } else { String::new() },
        degrees(data.current.temperature_2m, fahrenheit),
        known.text
    );
    let today = [known.range.as_ref().map(|range| words::say!("Dziś {}", "Today {}", range)), known.rain.clone()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ");
    [head, known.feels, today].into_iter().filter(|line| !line.is_empty()).collect::<Vec<_>>().join("\n")
}

/* ---- ruch ---- */

/// Czas, według którego rysunek się rusza, i jak często prosić o klatkę. Bez ruchu nie ma ani jednego, ani drugiego.
pub fn clock(moving: bool, still: bool, now: f64, falls: bool) -> (Option<f64>, Option<f64>) {
    if !moving || still {
        return (None, None);
    }
    // Krople, błyski i gwiazdy co 60 ms, a chmury i słońce co 240 ms. Klatki, o które prosi ktoś inny, niczego nie malują od nowa.
    let gap = if falls { 60.0 } else { 240.0 };
    let step = ((now + 0.5) / gap).floor() * gap;
    (Some(step), Some((step + gap - now).max(0.0)))
}

/// Miejsce w pętli, od zera do jednego. `ahead` to ujemne `animation-delay`.
fn turn(t: f64, ms: f64, ahead: f64) -> f32 {
    ((t + ahead) / ms).rem_euclid(1.0) as f32
}

/// `ease-in-out infinite alternate` od zera do jednego. Pierwsze przejście z `back` (`alternate-reverse`) idzie od końca.
fn sway(t: f64, ms: f64, back: bool) -> f32 {
    let k = (t / ms).rem_euclid(2.0);
    let k = if k > 1.0 { 2.0 - k } else { k } as f32;
    BOTH.at(if back { 1.0 - k } else { k })
}

/// Kolory z motywu, które rysunek bierze po nazwie roli.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Role {
    Sun,
    Cloud,
    Rain,
    Text,
}

/// Jeden kawałek rysunku: ścieżka, przekształcenie (już z ruchem), rola koloru, grubość kreski albo `None` dla wypełnienia.
#[derive(Clone)]
struct Piece {
    path: Rc<Path>,
    mat: Mat,
    role: Role,
    stroke: Option<f32>,
    opacity: f32,
}

fn path(text: &str) -> Rc<Path> {
    Rc::new(Path::read(text))
}

const CLOUD: &str = "M7 18.5h9.6a3.9 3.9 0 0 0 .5-7.8 5.6 5.6 0 0 0-10.8-1A4.4 4.4 0 0 0 7 18.5Z";
const RAYS: &str = "M12 3.2v2M12 18.8v2M3.2 12h2M18.8 12h2M5.8 5.8l1.4 1.4M16.8 16.8l1.4 1.4M18.2 5.8l-1.4 1.4M7.2 16.8l-1.4 1.4";
const CRESCENT: &str = "M18.5 14.6A7.2 7.2 0 0 1 9.4 5.5a7.2 7.2 0 1 0 9.1 9.1Z";
/// `stroke-width` z arkusza.
const LINE: f32 = 1.7;
/// Każda warstwa obraca się wokół swojego środka, a słońce za chmurą (`.aside`) wokół siebie.
const MIDDLE: Point = pt(VIEW / 2.0, VIEW / 2.0);
const ASIDE: Point = pt(60.3 * PCT, 22.8 * PCT);

fn disc() -> Rc<Path> {
    Rc::new(Path::oval(rect(7.8, 7.8, 8.4, 8.4)))
}

/// Jak `translate(x y) scale(k)` w SVG: najpierw skala, potem przesunięcie.
fn put(x: f32, y: f32, k: f32) -> Mat {
    Mat::scale(k, k).then(&Mat::shift(x, y))
}

/// Jak `translate(x%, y%)` warstwy, która ma rozmiar całego rysunku.
fn slide(x: f32, y: f32) -> Mat {
    Mat::shift(x * PCT, y * PCT)
}

/// Kawałki rysunku dla nieba w chwili `t` od jego pojawienia się (w milisekundach). `None` to obrazek bez ruchu: wszystko stoi
/// na swoim miejscu i jest w pełni widoczne.
fn pieces(kind: Kind, day: bool, force: u8, t: Option<f64>) -> Vec<Piece> {
    let near = |mat: Mat| t.map_or(mat, |t| mat.then(&slide(lerp(-5.0, 6.0, sway(t, 5500.0, false)), 0.0)));
    let far = |mat: Mat| t.map_or(mat, |t| mat.then(&slide(lerp(-5.0, 6.0, sway(t, 7500.0, true)), 0.0)));
    let rock = |mat: Mat| t.map_or(mat, |t| mat.then(&Mat::turn(lerp(-7.0, 6.0, sway(t, 7000.0, false))).around(MIDDLE)));
    let spin = |mat: Mat, pivot: Point| t.map_or(mat, |t| mat.then(&Mat::turn(turn(t, 26_000.0, 0.0) * 360.0).around(pivot)));
    let mist = |back: bool| t.map_or(Mat::ID, |t| slide(lerp(-9.0, 9.0, sway(t, 4500.0, back)), 0.0));
    let blink = |ahead: f64| t.map_or(1.0, |t| keys(turn(t, 2600.0, ahead), &[(0.5, 0.15)], BOTH, 1.0));
    let flash = t.map_or(1.0, |t| keys(turn(t, 3600.0, 0.0), &[(0.0, 1.0), (0.46, 1.0), (0.5, 0.1), (0.54, 1.0), (0.58, 0.1), (0.62, 1.0), (1.0, 1.0)], Curve::Linear, 1.0));

    let fill = |path: Rc<Path>, mat: Mat, role: Role| Piece { path, mat, role, stroke: None, opacity: 1.0 };
    let line = |text: &str, mat: Mat, role: Role, width: f32, opacity: f32| Piece { path: path(text), mat, role, stroke: Some(width), opacity };
    let cloud = |mat: Mat| fill(path(CLOUD), near(mat), Role::Cloud);
    let fall = |snow: bool, texts: &[&str]| -> Vec<Piece> {
        let pace = match force {
            _ if snow => 2600.0,
            1 => 1700.0,
            3 => 750.0,
            _ => 1150.0,
        };
        let (role, width) = if snow { (Role::Text, 2.4) } else { (Role::Rain, LINE) };
        texts.iter().zip([0.0, 0.37, 0.7]).map(|(text, ahead)| {
            let Some(t) = t else { return line(text, Mat::ID, role, width, 1.0) };
            let at = |frames: &[(f32, f32)]| keys(turn(t, pace, ahead * pace), frames, Curve::Linear, 0.0);
            let (x, y, opacity) = if snow {
                (at(&[(0.0, -4.0), (0.5, 5.0), (1.0, -3.0)]), at(&[(0.0, -12.0), (0.5, 1.0), (1.0, 14.0)]), at(&[(0.3, 1.0), (0.7, 1.0)]))
            } else {
                (at(&[(0.0, 3.0), (1.0, -4.0)]), at(&[(0.0, -12.0), (1.0, 14.0)]), at(&[(0.25, 1.0), (0.65, 1.0)]))
            };
            line(text, slide(x, y), role, width, opacity)
        }).collect()
    };
    let behind = put(5.6, -3.4, 0.74);
    let lifted = Mat::shift(0.0, -3.0);

    let mut out = match kind {
        Kind::Clear if day => vec![line(RAYS, spin(Mat::ID, MIDDLE), Role::Sun, LINE, 1.0), fill(disc(), Mat::ID, Role::Sun)],
        Kind::Clear => vec![
            fill(path(CRESCENT), rock(Mat::ID), Role::Sun),
            line("M17.6 5.2h.01", Mat::ID, Role::Sun, 1.8, blink(0.0)),
            line("M20.4 9.6h.01", Mat::ID, Role::Sun, 1.8, blink(1300.0)),
        ],
        Kind::Partly if day => vec![line(RAYS, spin(behind, ASIDE), Role::Sun, LINE * 0.74, 1.0), fill(disc(), behind, Role::Sun), cloud(Mat::ID)],
        Kind::Partly => vec![fill(path(CRESCENT), rock(behind), Role::Sun), cloud(Mat::ID)],
        Kind::Cloudy => vec![Piece { opacity: 0.45, ..fill(path(CLOUD), far(put(8.6, -1.6, 0.62)), Role::Cloud) }, cloud(Mat::ID)],
        Kind::Fog => vec![cloud(lifted), line("M5 18.4h14", mist(false), Role::Rain, LINE, 1.0), line("M7.5 21.2h9", mist(true), Role::Rain, LINE, 1.0)],
        Kind::Rain | Kind::Snow => vec![cloud(lifted)],
        Kind::Storm => vec![cloud(lifted), line("m12.6 15.8-2.4 3.4h3l-2 3", Mat::ID, Role::Sun, LINE, flash)],
    };
    out.extend(match kind {
        Kind::Rain => fall(false, &["m8.6 18-1 2.8", "m12.5 18-1 2.8", "m16.4 18-1 2.8"]),
        Kind::Snow => fall(true, &["M8 19h.01", "M12 20h.01", "M16 19h.01"]),
        Kind::Storm => fall(false, &["m8 18-1 2.8", "m17.4 18-1 2.8"]),
        _ => Vec::new(),
    });
    out
}

fn lerp(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// Kolory do rysowania, zebrane z motywu.
#[derive(Clone, Copy)]
struct Inks {
    sun: Color,
    cloud: Color,
    rain: Color,
    text: Color,
}

impl Inks {
    fn of(theme: &Theme) -> Self {
        Self { sun: theme.sun, cloud: theme.cloud, rain: theme.rain, text: theme.text }
    }
    fn get(&self, role: Role) -> Color {
        match role {
            Role::Sun => self.sun,
            Role::Cloud => self.cloud,
            Role::Rain => self.rain,
            Role::Text => self.text,
        }
    }
}

/// Rysunek pogody w kwadracie `size`. `moving=false` to obrazek, którego nikt nie ogląda: stoi i nie prosi o klatki.
/// Rusza się bez przerwy, więc kto go wstawia, daje mu własną warstwę (`layer`).
pub fn sky<M: 'static>(cx: &mut Cx, id: impl Into<Id>, code: i64, day: bool, size: f32, moving: bool) -> Node<M> {
    lined(cx, id, code, day, size, moving, None)
}

/// To samo z obwódką dookoła chmury i słońca, taką jaką mają na pasku.
pub fn lined<M: 'static>(cx: &mut Cx, id: impl Into<Id>, code: i64, day: bool, size: f32, moving: bool, edge: Option<Color>) -> Node<M> {
    let id: Id = id.into();
    let sight = describe(code);
    let falls = matches!(sight.kind, Kind::Rain | Kind::Snow | Kind::Storm) || sight.kind == Kind::Clear && !day;
    // Ruch zaczyna się razem z obrazkiem, a inne niebo zaczyna go od nowa.
    let since = if moving { cx.age(id.of(("sky", sight.kind as usize * 8 + sight.force as usize * 2 + day as usize))) } else { 0.0 };
    let (t, every) = clock(moving, cx.still, since, falls);
    if let Some(every) = every {
        cx.later(every);
    }
    let pieces = pieces(sight.kind, day, sight.force, t);
    let inks = Inks::of(&theme::now());
    draw(size, size, move |bounds: Rect, _| paint(&pieces, inks, edge, bounds)).id(id)
}

/// Zamienia kawałki na polecenia rysowania w prostokącie, skalując z jednostek rysunku.
fn paint(pieces: &[Piece], inks: Inks, edge: Option<Color>, bounds: Rect) -> Vec<Cmd> {
    let k = bounds.w / VIEW;
    let place = Mat::scale(k, k).then(&Mat::shift(bounds.x, bounds.y));
    pieces
        .iter()
        .filter(|piece| piece.opacity > 0.0)
        .flat_map(|piece| {
            let shape = || Shape::Path(piece.path.clone(), piece.mat.then(&place));
            let color = Paint::Solid(inks.get(piece.role).fade(piece.opacity));
            match piece.stroke {
                Some(width) => [Some(Cmd::Line(shape(), color, pen(width * k))), None],
                None => [Some(Cmd::Fill(shape(), color)), edge.map(|edge| Cmd::Line(shape(), Paint::Solid(edge.fade(piece.opacity)), pen(LINE * k)))],
            }
        })
        .flatten()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{geom::{Edges, Size}, gfx::Gfx, node::row, stage::{Stage, View}};

    fn weather(code: i64, unit: Unit, beside: Beside) -> Weather {
        Weather {
            place: Place { name: "Kraków".into(), ..Place::default() },
            show_place: false,
            options: Options { unit, beside, ..Options::default() },
            data: Some(Forecast {
                current: Current { temperature_2m: 3.4, apparent_temperature: -1.5, weather_code: code, is_day: 1, wind_speed_10m: 12.0, relative_humidity_2m: 80 },
                daily: Daily { temperature_2m_min: vec![-2.0], temperature_2m_max: vec![5.0], precipitation_probability_max: vec![Some(40.0)], ..Daily::default() },
                ..Forecast::default()
            }),
        }
    }

    #[test]
    fn codes_take_the_sky_and_the_force_of_the_table() {
        assert_eq!(describe(0).kind, Kind::Clear);
        assert_eq!(describe(65), Sight { kind: Kind::Rain, force: 3, text: "Ulewny deszcz".into() });
        assert_eq!(describe(96).kind, Kind::Storm);
        assert_eq!(describe(999).text, "Brak opisu");
    }

    #[test]
    fn degrees_round_like_javascript_and_never_show_minus_zero() {
        assert_eq!(degrees(-0.2, false), "0°");
        assert_eq!(degrees(-3.5, false), "−3°");
        assert_eq!(degrees(2.5, false), "3°");
        assert_eq!(degrees(10.0, true), "50°");
        assert_eq!(wind(12.0, true), "7 mph");
    }

    #[test]
    fn beside_follows_the_choice_and_falls_back_when_missing() {
        assert_eq!(beside(&weather(3, Unit::Celsius, Beside::Nothing)), "");
        assert_eq!(beside(&weather(3, Unit::Celsius, Beside::Rain)), "Opady 40%");
        let mut no_rain = weather(3, Unit::Celsius, Beside::Rain);
        no_rain.data.as_mut().unwrap().daily.precipitation_probability_max = vec![None];
        assert_eq!(beside(&no_rain), "Pochmurno");
    }

    #[test]
    fn tooltip_is_the_one_of_show_weather() {
        let text = tooltip(&weather(3, Unit::Celsius, Beside::Text));
        assert_eq!(text, "3°, Pochmurno\nOdczuwalna −1°\nDziś od −2° do 5°, Opady 40%");
    }

    #[test]
    fn a_still_picture_asks_for_no_frames() {
        assert_eq!(clock(false, false, 500.0, true), (None, None));
        assert_eq!(clock(true, true, 500.0, false), (None, None));
        assert_eq!(clock(true, false, 500.0, true), (Some(480.0), Some(40.0)));
        assert_eq!(clock(true, false, 539.75, true), (Some(540.0), Some(60.25)));
        assert_eq!(clock(true, false, 500.0, false), (Some(480.0), Some(220.0)));
    }

    struct One {
        code: i64,
        day: bool,
        size: f32,
        moving: bool,
    }

    /// Zapas dookoła obrazka, żeby było widać, co z niego wychodzi.
    const ROOM: f32 = 40.0;

    impl View for One {
        type Msg = ();
        fn view(&mut self, cx: &mut Cx) -> Node<()> {
            row([sky(cx, "sky", self.code, self.day, self.size, self.moving)]).pad(Edges::all(ROOM))
        }
        fn update(&mut self, _: (), _: &mut Cx) {}
    }

    fn stage(gfx: &Rc<Gfx>, one: One) -> Stage<One> {
        let side = one.size + 2.0 * ROOM;
        Stage::new(one, Cx::new(gfx.clone(), Size { w: side, h: side }, 1.0))
    }

    const CODES: [i64; 28] = [0, 1, 2, 3, 45, 48, 51, 53, 55, 56, 57, 61, 63, 65, 66, 67, 71, 73, 75, 77, 80, 81, 82, 85, 86, 95, 96, 99];

    #[test]
    fn every_sky_stays_in_its_box_whatever_the_size_and_the_moment() {
        let gfx = Rc::new(Gfx::new().unwrap());
        for code in CODES {
            for (day, size) in [(true, 22.0), (false, 24.0), (true, 96.0), (false, 96.0)] {
                let mut stage = stage(&gfx, One { code, day, size, moving: true });
                for now in [1000.0, 1330.0, 1710.0, 2450.0, 4700.0, 9100.0] {
                    stage.frame(now);
                    let shot = stage.shot();
                    // Promień słońca za chmurą wychodzi najdalej: o 1,7 jednostki nad obrazek. Tyle samo wystaje w SVG.
                    let (low, high) = (ROOM - size * 1.8 / VIEW - 1.0, ROOM + size * (1.0 + 1.8 / VIEW) + 1.0);
                    for (i, pixel) in shot.data.chunks_exact(4).enumerate() {
                        let (x, y) = ((i as u32 % shot.w) as f32, (i as u32 / shot.w) as f32);
                        assert!(pixel[3] == 0 || (x >= low && x < high && y >= low && y < high), "kod {code}, dzień {day}, bok {size}, chwila {now}: ślad w ({x}, {y})");
                    }
                }
            }
        }
    }

    /// Gdzie są krople albo płatki, w jednostkach rysunku, i jak mocno je widać.
    fn falling(kind: Kind, force: u8, t: f64) -> Vec<(f32, f32, f32)> {
        pieces(kind, true, force, Some(t)).into_iter().skip(if kind == Kind::Storm { 2 } else { 1 }).map(|p| (p.mat.x, p.mat.y, p.opacity)).collect()
    }

    #[test]
    fn drops_fall_by_the_percents_of_the_sheet() {
        let near = |a: (f32, f32, f32), b: (f32, f32, f32)| (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3 && (a.2 - b.2).abs() < 1e-3;
        let start = falling(Kind::Rain, 2, 0.0);
        assert!(near(start[0], (3.0 * PCT, -12.0 * PCT, 0.0)), "{start:?}");
        assert!(near(start[1], (0.41 * PCT, -2.38 * PCT, 1.0)), "druga jest o 37% dalej: {start:?}");
        assert!(near(start[2], (-1.9 * PCT, 6.2 * PCT, 0.3 / 0.35)), "trzecia o 70%: {start:?}");
        assert!(near(falling(Kind::Storm, 3, 375.0)[0], (-0.5 * PCT, PCT, 1.0)), "ulewa spada w 750 ms");
        assert!(near(falling(Kind::Snow, 1, 1300.0)[0], (5.0 * PCT, PCT, 1.0)), "śnieg zawsze w 2,6 s");
    }

    #[test]
    fn clouds_ease_at_both_ends_and_the_sun_turns_around_itself() {
        let x = |t: f64| pieces(Kind::Rain, true, 1, Some(t))[0].mat.x / PCT;
        assert!((x(0.0) + 5.0).abs() < 1e-3 && (x(2750.0) - 0.5).abs() < 1e-2 && (x(5500.0) - 6.0).abs() < 1e-3);
        assert!((x(1375.0) - (-5.0 + 11.0 * BOTH.at(0.25))).abs() < 1e-3);
        let sun = |t: f64| pieces(Kind::Partly, true, 0, Some(t))[0].mat.apply(pt(12.0, 12.0));
        assert!((sun(6500.0).x - sun(0.0).x).abs() < 0.03 && (sun(6500.0).y - sun(0.0).y).abs() < 0.03, "środek promieni stoi w miejscu");
        assert!((sun(0.0).x - 14.48).abs() < 1e-3 && (sun(0.0).y - 5.48).abs() < 1e-3);
    }

    #[test]
    fn without_movement_everything_is_in_place_and_visible() {
        for kind in [Kind::Clear, Kind::Partly, Kind::Fog, Kind::Rain, Kind::Snow, Kind::Storm] {
            assert!(pieces(kind, false, 2, None).iter().all(|piece| piece.opacity == 1.0), "{kind:?}");
        }
        assert!(pieces(Kind::Rain, true, 2, None)[1..].iter().all(|drop| drop.mat == Mat::ID));
        let gfx = Rc::new(Gfx::new().unwrap());
        let mut still = stage(&gfx, One { code: 63, day: true, size: 24.0, moving: false });
        still.frame(1000.0);
        still.frame(1016.0);
        assert_eq!(still.due(), None, "nikt nie patrzy");
        let mut calm = stage(&gfx, One { code: 63, day: true, size: 24.0, moving: true });
        calm.cx.motion.still = true;
        calm.frame(1000.0);
        assert_eq!(calm.due(), None, "animacje wyłączone");
        let mut rain = stage(&gfx, One { code: 63, day: true, size: 24.0, moving: true });
        rain.frame(1000.0);
        assert_eq!(rain.due(), Some(1060.0));
    }

    #[test]
    fn the_movement_starts_with_the_picture_and_again_with_another_sky() {
        let gfx = Rc::new(Gfx::new().unwrap());
        let mut stage = stage(&gfx, One { code: 63, day: true, size: 48.0, moving: true });
        stage.frame(5000.0);
        let first = stage.shot().data;
        stage.frame(5300.0);
        assert!(first != stage.shot().data);
        stage.view.code = 73;
        stage.frame(5400.0);
        stage.view.code = 63;
        stage.frame(7777.0);
        assert!(first == stage.shot().data);
    }
}
