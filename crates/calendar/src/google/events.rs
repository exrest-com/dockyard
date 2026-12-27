//! Wydarzenia z Google. Powtarzane przychodzą już rozpisane na dni, więc nie trzeba niczego liczyć.

use crate::{
    date::{read_day, read_time, write, DAY},
    event::{Calendar, Clock, Stamp, EFFORT},
    file::{is_meeting, Draft, TITLE},
    line::plain,
    rule::Effort,
    zone::offset,
    Trouble,
};
use serde_json::Value;

/// Pół roku wstecz i półtora roku naprzód.
const BACK: i64 = 183 * DAY;
const AHEAD: i64 = 548 * DAY;
/// Tyle wydarzeń jednego kalendarza bierzemy najwyżej, od najwcześniejszych.
const MOST: usize = 10_000;
/// Google może dać na stronie mniej, niż prosimy, także zero.
const PAGES: usize = 40;
/// Opisy i goście w ogóle tu nie przychodzą.
const FIELDS: &str = "nextPageToken,summary,items(status,eventType,summary,location,hangoutLink,start(date,dateTime),end(date,dateTime))";

/// `ask` pyta Google o stronę z podanymi parametrami.
pub fn load(now: i64, ask: impl Fn(&[(&str, &str)]) -> Result<Value, Trouble>) -> Result<Calendar, Trouble> {
    let [from, to] = [now - BACK, now + AHEAD].map(|moment| write(moment) + "Z");
    let (mut drafts, mut name, mut page) = (Vec::new(), None, String::new());
    for _ in 0..PAGES {
        let mut asked = vec![("singleEvents", "true"), ("showDeleted", "false"), ("orderBy", "startTime"), ("maxResults", "2500"), ("timeZone", "UTC"), ("timeMin", &from), ("timeMax", &to), ("fields", FIELDS)];
        asked.extend((!page.is_empty()).then_some(("pageToken", page.as_str())));
        let answer = ask(&asked)?;
        name = name.or_else(|| plain(answer["summary"].as_str()?, " ", super::NAME));
        drafts.extend(answer["items"].as_array().into_iter().flatten().filter_map(draft));
        match answer["nextPageToken"].as_str() {
            Some(next) if next != page && drafts.len() < MOST => page = next.to_owned(),
            _ => break,
        }
    }
    drafts.truncate(MOST);
    Ok(Calendar::new(name, Vec::new(), drafts, &mut Effort::new(EFFORT)))
}

fn draft(one: &Value) -> Option<Draft> {
    // „Pracuję z biura” Google pokazuje jako dopisek do dnia. Tu stałoby jako wydarzenie, i to codziennie.
    if one["eventType"] == "workingLocation" {
        return None;
    }
    let text = |field: &str, gap| plain(one[field].as_str()?, gap, TITLE);
    Some(Draft {
        title: text("summary", " "),
        place: text("location", ", "),
        meeting: one["hangoutLink"].as_str().filter(|address| is_meeting(address)).map(Into::into),
        start: Some(stamp(&one["start"])?),
        end: stamp(&one["end"]),
        cancelled: one["status"] == "cancelled",
        ..Draft::default()
    })
}

/// `{ "date": "2026-12-27" }` albo `{ "dateTime": "2026-12-27T10:00:00+01:00" }`
fn stamp(from: &Value) -> Option<Stamp> {
    let day = |text: &str| Some(read_day(&text.replace('-', ""))? * DAY);
    if let Some(date) = from["date"].as_str() {
        return Some(Stamp { wall: day(date)?, clock: Clock::Day });
    }
    let (date, time) = from["dateTime"].as_str()?.split_once('T')?;
    let (time, rest) = time.split_at_checked("10:00:00".len())?;
    let wall = day(date)? + read_time(&time.replace(':', ""))?;
    match rest.trim_start_matches(|letter: char| letter == '.' || letter.is_ascii_digit()) {
        "" => Some(Stamp { wall, clock: Clock::Local }),
        "Z" => Some(Stamp { wall, clock: Clock::Utc }),
        zone => Some(Stamp { wall: wall - offset(&zone.replace(':', ""))?, clock: Clock::Utc }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;

    const NOW: i64 = 1_798_329_600; // 27 grudnia 2026

    fn calendar(items: Value) -> Calendar {
        load(NOW, |_| Ok(json!({ "summary": "Praca", "items": items }))).unwrap()
    }

    fn times(calendar: &Calendar) -> Vec<(String, String, bool)> {
        calendar.between(NOW - DAY, NOW + 9 * DAY, 99).into_iter().map(|one| (one.start, one.end, one.whole)).collect()
    }

    #[test]
    fn asks_only_for_what_is_shown() {
        let seen = RefCell::new(Vec::new());
        load(NOW, |asked| {
            seen.borrow_mut().extend(asked.iter().map(|(name, value)| format!("{name}={value}")));
            Ok(json!({}))
        }).unwrap();
        let seen = seen.into_inner();
        for wanted in ["singleEvents=true", "showDeleted=false", "maxResults=2500", "timeMin=2026-06-27T00:00:00Z", "timeMax=2028-06-27T00:00:00Z"] {
            assert!(seen.iter().any(|one| one == wanted), "{wanted}: {seen:?}");
        }
        assert!(!["description", "attendees", "creator", "organizer", "htmlLink"].iter().any(|field| FIELDS.contains(field)));
    }

    #[test]
    fn events_look_like_those_from_a_file() {
        let calendar = calendar(json!([
            { "status": "confirmed", "eventType": "default", "summary": " Stand-up \\n ", "location": "Sala 1\nParter", "hangoutLink": "https://meet.google.com/abc-defg-hij", "start": { "dateTime": "2026-12-27T10:00:00+01:00" }, "end": { "dateTime": "2026-12-27T10:30:00+01:00" } },
            { "status": "cancelled", "summary": "Odwołane", "start": { "dateTime": "2026-12-27T11:00:00Z" }, "end": { "dateTime": "2026-12-27T12:00:00Z" } },
            { "eventType": "workingLocation", "summary": "Biuro", "start": { "date": "2026-12-27" }, "end": { "date": "2026-12-28" } },
            { "hangoutLink": "https://meet.google.com.example.org/abc", "start": { "dateTime": "2026-12-28T09:00:00Z" } },
        ]));
        assert_eq!(calendar.name.as_deref(), Some("Praca"));
        let found = calendar.between(NOW, NOW + 3 * DAY, 9);
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].title.as_deref(), found[0].place.as_deref(), found[0].meeting.as_deref()), (Some("Stand-up \\n"), Some("Sala 1, Parter"), Some("https://meet.google.com/abc-defg-hij")));
        assert_eq!((found[0].start.as_str(), found[0].end.as_str(), found[0].whole), ("2026-12-27T09:00:00Z", "2026-12-27T09:30:00Z", false));
        assert_eq!((&found[1].title, &found[1].meeting, found[1].start.as_str(), found[1].end.as_str()), (&None, &None, "2026-12-28T09:00:00Z", "2026-12-28T09:00:00Z"));
    }

    #[test]
    fn whole_days_and_other_zones() {
        let found = times(&calendar(json!([
            { "start": { "date": "2026-12-27" }, "end": { "date": "2026-12-29" } }, // koniec to pierwszy dzień po
            { "start": { "date": "2026-12-30" } },
            { "start": { "dateTime": "2026-12-31T23:30:00-05:00" }, "end": { "dateTime": "2027-01-01T09:15:00.000+05:45" } },
            { "start": { "dateTime": "2027-01-02T08:00:00" }, "end": { "dateTime": "2027-01-02T09:00:00" } },
        ])));
        let wanted = [("2026-12-27T00:00:00", "2026-12-29T00:00:00", true), ("2026-12-30T00:00:00", "2026-12-31T00:00:00", true), ("2027-01-01T04:30:00Z", "2027-01-01T04:30:00Z", false), ("2027-01-02T08:00:00", "2027-01-02T09:00:00", false)];
        assert_eq!(found, wanted.map(|(start, end, whole)| (start.to_owned(), end.to_owned(), whole)));
    }

    #[test]
    fn a_broken_event_does_not_take_others_with_it() {
        let found = times(&calendar(json!([
            7, {}, { "start": {} }, { "start": { "date": "2026-13-40" } }, { "start": { "dateTime": "jutro" } }, { "start": { "dateTime": "2026-12-27T10" } }, { "start": { "dateTime": "2026-12-27T10:00:00+99" } }, { "start": { "dateTime": "2026-12-27Tżółwżółw" } },
            { "summary": 5, "end": 5, "start": { "dateTime": "2026-12-27T10:00:00Z" } },
        ])));
        assert_eq!(found, [("2026-12-27T10:00:00Z".to_owned(), "2026-12-27T10:00:00Z".to_owned(), false)]);
    }

    #[test]
    fn pages_follow_one_another_but_not_forever() {
        let many = |count: usize| Value::from(vec![json!({ "start": { "dateTime": "2026-12-27T10:00:00Z" } }); count]);
        let count = |calendar: Calendar| calendar.between(NOW, NOW + DAY, 99_999).len();
        let turn = RefCell::new(Vec::new());
        let page = |asked: &[(&str, &str)]| asked.iter().find(|(name, _)| *name == "pageToken").map_or("", |(_, value)| value).to_owned();
        let found = load(NOW, |asked| {
            turn.borrow_mut().push(page(asked));
            Ok(match turn.borrow().len() {
                1 => json!({ "items": many(2), "nextPageToken": "a/b" }),
                2 => json!({ "items": [], "nextPageToken": "c" }), // pusta strona to jeszcze nie koniec
                _ => json!({ "items": many(1) }),
            })
        });
        assert_eq!((count(found.unwrap()), turn.take()), (3, vec![String::new(), "a/b".into(), "c".into()]));

        let asked = RefCell::new(0);
        let next = || {
            *asked.borrow_mut() += 1;
            asked.borrow().to_string()
        };
        assert_eq!(count(load(NOW, |_| Ok(json!({ "items": many(2500), "nextPageToken": next() }))).unwrap()), MOST);
        assert_eq!(asked.take(), 4);
        load(NOW, |_| Ok(json!({ "nextPageToken": next() }))).unwrap();
        assert_eq!(asked.take(), PAGES);
        load(NOW, |_| { next(); Ok(json!({ "nextPageToken": "ciągle ta sama" })) }).unwrap();
        assert_eq!(asked.take(), 2);
        assert_eq!(load(NOW, |asked| if page(asked).is_empty() { Ok(json!({ "nextPageToken": "a" })) } else { Err(Trouble::Away) }).unwrap_err(), Trouble::Away, "połowa kalendarza to nie kalendarz");
    }
}
