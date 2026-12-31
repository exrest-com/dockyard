//! Pogoda obok miesiąca, tylko w wyspie: teraz, najbliższe godziny jako linia i kilka następnych dni.

use super::Msg;
use crate::{
    sky::{self, degrees, facts, sky, Hourly, Unit, Weather},
    theme::Theme,
    time,
};
use canvas::{
    geom::{pt, Edges, Mat},
    gfx::{pen, Cmd, Shape},
    node::{blank, column, draw, row, text, Id, Node, Pack, Ring, Role, Side},
    stage::Cx,
    svg::{Path, Seg},
    text::{Align, Face, Run},
};
use std::rc::Rc;
use words::pick;

/// Rysunek temperatury i miejsce na liczby nad nim.
const VIEW: (f32, f32) = (320.0, 58.0);
const EDGE: f32 = 16.0;

/// Punkty linii w jednostkach rysunku, dla najwyżej trzynastu godzin.
fn spots(heat: &[f64]) -> Vec<(f32, f32)> {
    let (low, high) = heat.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), one| (low.min(*one), high.max(*one)));
    let span = if high > low { high - low } else { 1.0 };
    let last = heat.len().saturating_sub(1).max(1) as f32;
    heat.iter().enumerate().map(|(i, one)| ((EDGE + i as f32 / last * (VIEW.0 - 2.0 * EDGE)).round(), (18.0 + (1.0 - (one - low) / span) as f32 * (VIEW.1 - 24.0)).round())).collect()
}

/// Gładka linia przez wszystkie punkty.
fn smooth(spots: &[(f32, f32)]) -> Vec<Seg> {
    let mut segs: Vec<_> = spots.first().map(|(x, y)| Seg::Move(pt(*x, *y))).into_iter().collect();
    segs.extend(spots.windows(2).map(|two| {
        let ((a, b), (x, y)) = (two[0], two[1]);
        let half = (a + x) / 2.0;
        Seg::Curve(pt(half, b), pt(half, y), pt(x, y))
    }));
    segs
}

fn curve(theme: &Theme, hourly: &Hourly, wide: f32, deg: &dyn Fn(f64) -> String) -> Vec<Node<Msg>> {
    let count = hourly.time.len().min(hourly.temperature_2m.len()).min(13);
    let (times, heat) = (&hourly.time[..count], &hourly.temperature_2m[..count]);
    let spots = spots(heat);
    let (Some(first), Some(last)) = (spots.first(), spots.last()) else { return Vec::new() };
    let k = wide / VIEW.0;
    let line = smooth(&spots);
    let mut under = line.clone();
    under.extend([Seg::Line(pt(last.0, VIEW.1)), Seg::Line(pt(first.0, VIEW.1)), Seg::Close]);
    let (line, under, accent) = (Rc::new(Path::new(line)), Rc::new(Path::new(under)), theme.accent);
    let drawn = draw(wide, VIEW.1 * k, move |r, _| {
        let place = Mat::scale(k, k).then(&Mat::shift(r.x, r.y));
        vec![Cmd::Fill(Shape::Path(under.clone(), place), accent.fade(0.13).into()), Cmd::Line(Shape::Path(line.clone(), place), accent.into(), pen(2.0 * k))]
    });
    let size = 11.5 * k;
    // Pismo stoi na linii, która leży tyle pod górą jego wiersza.
    let labels = spots.iter().zip(heat).step_by(3).map(|((x, y), one)| text(deg(*one)).font(size, 400).tabular().text_align(Align::Center).w(60.0).at(x * k - 30.0, ((y - 6.0) * k - size * 1.089).round()));
    let hours = spots.iter().zip(times).step_by(3).map(|((x, _), when)| {
        text(when.get(11..16).unwrap_or("")).font(11.5, 400).line(16.0).tabular().text_align(Align::Center).w(60.0).at(x * k - 30.0, 0.0)
    });
    vec![blank().h(VIEW.1 * k).margin(Edges { t: 10.0, ..Edges::default() }).kid(drawn.at(0.0, 0.0)).kids(labels), blank().h(16.0).margin(Edges { t: 3.0, ..Edges::default() }).ink(theme.muted).kids(hours)]
}

/// `wide` to szerokość treści, `plan`, gdy pod spodem są wydarzenia: na oba nie ma miejsca, a plan jest ważniejszy od następnych dni.
pub fn outside(cx: &mut Cx, theme: &Theme, weather: &Weather, wide: f32, plan: bool, moving: bool) -> Option<Node<Msg>> {
    let (data, known) = (weather.data.as_ref()?, facts(weather)?);
    let deg = |value: f64| degrees(value, weather.options.unit == Unit::Fahrenheit);
    let now = &data.current;
    let more = if weather.show_place { format!("{}, {}", known.feels, weather.place.name) } else { known.feels };
    let icon = sky(cx, "outside-now", now.weather_code, now.is_day != 0, 44.0, moving).layer();
    let air = column([text(known.text).font(13.0, 600), text(more).font(13.0 * 5.0 / 6.0, 400).ink(theme.muted)]).margin(Edges::sides(13.0, 0.0)).flex();
    let mut kids = vec![row([icon, text(deg(now.temperature_2m)).font(38.0, 300).line(38.0).face(Face::Display).spacing(-0.02).shrink(0.0), air]).gap(10.0).role(Role::Text, "")];
    kids.extend(curve(theme, &data.hourly, wide, &deg));
    if !plan {
        let daily = &data.daily;
        let list: Vec<_> = daily.time.iter().enumerate().skip(1).take(5).map(|(i, date)| {
            let name = time::read(&format!("{date}T12:00:00Z")).map_or("", |at| time::Local::new(at, 0).letters());
            let icon = sky::sky(cx, Id::from("outside-day").of(i), daily.weather_code.get(i).copied().unwrap_or(-1), true, 26.0, moving).layer();
            let warm = |list: &[f64]| list.get(i).map_or(String::new(), |one| deg(*one));
            let small = |words: String| text(words).font(12.0, 400).tabular().ink(theme.muted);
            column([small(name.into()), icon, text(warm(&daily.temperature_2m_max)).font(13.0, 600).tabular(), small(warm(&daily.temperature_2m_min))]).align(Side::Center).gap(4.0).min_w(40.0).role(Role::Text, "")
        }).collect();
        kids.push(column([blank().h(1.0).fill(theme.line), row(list).pack(Pack::Between).align(Side::Start).pad(Edges { t: 12.0, ..Edges::default() })]).margin(Edges { t: 14.0, ..Edges::default() }));
    }
    // Licencja danych wymaga linku obok pogody.
    let credit = pick("Dane pogodowe: Open-Meteo.com", "Weather data: Open-Meteo.com");
    let over = cx.hovered("credit") || cx.ringed("credit");
    let words = text(credit).font(11.0, 400).when(over, |node| node.runs(vec![Run { from: 0, len: credit.encode_utf16().count() as u32, underline: true, ..Run::default() }]));
    kids.push(row([words]).id("credit").own(Side::Center).margin(Edges { t: 8.0, ..Edges::default() }).pad(Edges::sides(1.0, 8.0)).round(theme.small).ink(theme.muted).opacity(if over { 1.0 } else { 0.8 })
        .click(Msg::Source).ring(Ring::Off).role(Role::Link, credit).tip("https://open-meteo.com"));
    Some(column(kids).id("outside").pad(Edges::css(20.0, 20.0, 4.0, 14.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_goes_through_every_hour_from_the_warmest_at_the_top() {
        let all = spots(&[-3.0, -3.0, -8.0, -6.0]);
        assert_eq!(all, [(16.0, 18.0), (112.0, 18.0), (208.0, 52.0), (304.0, 38.0)]);
        assert_eq!(spots(&[2.0, 2.0]), [(16.0, 52.0), (304.0, 52.0)], "równa temperatura to równa linia");
        assert_eq!(smooth(&all).len(), 4);
        assert!(smooth(&[]).is_empty());
    }
}
