//! Pogoda na pasku: ruchomy obrazek, stopnie i jedno słowo obok. Liczby i nazwy są w `sky`.

use super::{share::Fit, wide};
use crate::{
    look::Bar,
    rail::Rail,
    sky::{self, Weather},
    theme,
    touch::{isle, pose, Pose, REST},
};
use canvas::{
    geom::Edges,
    node::{row, text, Id, Node, Pack, Role},
    stage::Cx,
};
use words::pick;

/// Na krótszy skrawek tekstu szkoda miejsca.
const SCRAP: f32 = 30.0;
/// Długa nazwa miejscowości nie rozpycha paska.
const WORDY: f32 = 300.0;

pub struct Forecast {
    weather: Option<Weather>,
    /// Ostatnie pytanie się nie udało.
    trouble: Option<String>,
}

impl Default for Forecast {
    fn default() -> Self {
        Forecast { weather: None, trouble: None }
    }
}

impl Forecast {
    /// Zwraca, czy to już prawdziwa treść, na którą czekało miejsce.
    pub fn set(&mut self, next: Result<Weather, String>) -> bool {
        match next {
            Ok(weather) => {
                self.trouble = None;
                // Bez wybranego miejsca nie ma też prognozy; zostaje zachęta.
                if weather.data.is_some() || self.weather.is_none() {
                    self.weather = weather.data.is_some().then_some(weather);
                }
                true
            }
            // Zostaje ostatnia znana pogoda; kolejna próba za chwilę.
            Err(reason) => {
                self.trouble = Some(reason);
                false
            }
        }
    }

    pub fn code(&self) -> (i64, bool) {
        let now = self.weather.as_ref().and_then(|weather| weather.data.as_ref()).map(|data| &data.current);
        now.map_or((2, true), |now| (now.weather_code, now.is_day != 0))
    }
    /// Niebo dla żywego tła, dopóki nie wiadomo jakie, `None`.
    pub fn sky(&self) -> Option<(sky::Kind, bool)> {
        self.weather.as_ref().map(|_| self.code()).map(|(code, day)| crate::life::sky_of(code, day))
    }

    fn degrees(&self) -> String {
        let Some(weather) = &self.weather else { return String::new() };
        weather.data.as_ref().map_or(String::new(), |data| sky::degrees(data.current.temperature_2m, weather.options.unit == sky::Unit::Fahrenheit))
    }
    fn words(&self) -> String {
        match (&self.weather, &self.trouble) {
            (Some(weather), _) => sky::beside(weather),
            (None, Some(_)) => pick("Pogoda", "Weather").into(), // miejscowość jest ustawiona, tylko prognozy jeszcze nie ma
            _ => pick("Ustaw pogodę", "Set the weather").into(),
        }
    }

    /// Szerokość całości i samego napisu obok stopni.
    fn natural(&self, cx: &Cx, rail: &Rail) -> (f32, f32) {
        let (gap, left, right, sky, size) = sizes(rail);
        let (degrees, words) = (self.degrees(), self.words());
        let one = |given: &str, width: f32| if given.is_empty() { 0.0 } else { gap + width };
        let words_wide = wide(cx, &words, 13.0, 400, false);
        let whole = 2.0 + left + sky + one(&degrees, wide(cx, &degrees, size, 600, true)) + one(&words, words_wide) + right;
        (whole.ceil(), words_wide)
    }

    pub fn fit(&self, cx: &Cx, rail: &Rail, chosen: Option<f32>) -> (Fit, f32) {
        let (natural, words) = self.natural(cx, rail);
        // Bez napisu obok stopni nie ma czym wypełnić szerszego pola.
        let bare = self.words().is_empty();
        let want = if bare { chosen.unwrap_or(natural).min(natural) } else { chosen.unwrap_or(natural.min(WORDY)) };
        let min = want.min(64.0);
        // Gdy na opis pogody zostałoby tylko parę liter, widget od razu zwija się do obrazka i stopni.
        (Fit::Words { want, min, legible: if bare { natural } else { natural - words + SCRAP } }, min)
    }

    pub fn node<M: Clone + 'static>(&self, cx: &mut Cx, rail: &Rail, _bar: &Bar, width: f32, open: M) -> Node<M> {
        let id = Id::from("weather");
        let theme = theme::now();
        let (natural, words_wide) = self.natural(cx, rail);
        let (degrees, words) = (self.degrees(), self.words());
        let small = if words.is_empty() { width < natural.floor() } else { width - (natural - words_wide) < SCRAP.min(words_wide) };
        let (gap, left, right, side, size) = sizes(rail);
        let (gap, side, size) = match (small, rail.low) {
            (false, _) => (gap, side, size),
            (true, false) => (3.0, 22.0, 14.0),
            (true, true) => (4.0, side, 13.0),
        };
        let (code, day) = self.code();
        let hovered = cx.hovered(id);
        let mat = pose(cx, id.of("icon"), hovered, false, Pose { y: -1.0, size: 1.2, ..REST }, REST);
        let icon = sky::lined(cx, id.of("sky"), code, day, side, true, Some(theme.text)).layer().mat(mat);
        let mut inside = row([icon]).gap(gap).pad(if small { Edges::sides(0.0, 4.0) } else { Edges::css(0.0, right, 0.0, left) }).when(small, |node| node.pack(Pack::Center)).grow(1.0);
        if !degrees.is_empty() {
            inside = inside.kid(text(degrees.clone()).font(size, 600).tabular().shrink(0.0));
        }
        if !small && !words.is_empty() {
            inside = inside.kid(text(words.clone()).ink(theme.muted).flex());
        }
        let about = match (&self.trouble, &self.weather) {
            (Some(reason), _) => reason.clone(),
            (_, Some(weather)) => sky::tooltip(weather),
            _ => pick("Pogoda", "Weather").into(),
        };
        isle(cx, rail, inside, id, false, 120.0).w(width).click(open).tip(about).role(Role::Button, format!("{degrees} {words}").trim())
    }
}

/// Odstęp między częściami, marginesy, bok obrazka i wielkość stopni.
fn sizes(rail: &Rail) -> (f32, f32, f32, f32, f32) {
    if rail.low { (6.0, 8.0, 10.0, rail.cell - 4.0, 13.0) } else { (8.0, 10.0, 14.0, 24.0, 15.0) }
}
