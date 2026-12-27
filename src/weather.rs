//! Pogoda z Open-Meteo: bez konta i klucza. Wysyłamy tylko współrzędne wybranej miejscowości.

use crate::{config::lenient, shell::Com};
use serde::{de::DeserializeOwned, Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::{
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{HRESULT, HSTRING},
    Devices::Geolocation::{GeolocationAccessStatus, Geolocator},
    Foundation::{TimeSpan, Uri},
    Web::Http::{Filters::HttpBaseProtocolFilter, HttpClient},
    Win32::Foundation::ERROR_TIMEOUT,
};
use windows_future::AsyncStatus;

const FRESH: Duration = Duration::from_secs(4 * 60); // krócej niż przerwa między pytaniami paska
/// Zaraz po zmianie wyglądu wszystkie strony pytają o prognozę od nowa. Tak długo dostają tę, która już jest, i dopóki nie jest starsza niż `ENOUGH`.
const REDRAW: Duration = Duration::from_secs(5);
const ENOUGH: Duration = Duration::from_secs(10 * 60);
/// Po tylu godzinach prognozy nie pokazujemy nawet bez internetu: jej „teraz” dawno minęło.
const STALE: Duration = Duration::from_secs(3 * 60 * 60);
const LOCATION_FRESH: Duration = Duration::from_secs(30 * 60);
const LOCATION_RETRY: Duration = Duration::from_secs(4 * 60);

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    #[serde(default)]
    pub region: String,
    pub latitude: f64,
    pub longitude: f64,
    /// Położenie bierzemy z usługi lokalizacji Windows, zamiast z wybranej miejscowości.
    #[serde(default)]
    pub auto: bool,
}

/// Stopnie i wiatr. Prognoza przychodzi zawsze w stopniach Celsjusza i km/h, a przelicza ją strona (ui/sky.js).
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    #[default]
    Celsius,
    Fahrenheit,
}

/// Co stoi na pasku obok stopni.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Beside {
    Nothing,
    /// Opis: „Pochmurno”.
    #[default]
    Text,
    Feels,
    Place,
    /// Najniższa i najwyższa temperatura dnia.
    Range,
    /// Szansa opadów w ciągu dnia.
    Rain,
}

/// Jak wygląda pogoda na pasku i co pokazuje jej okienko. Każde pole czyta się osobno, więc zepsute wraca samo do domyślnego.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Options {
    #[serde(deserialize_with = "usual")]
    unit: Unit,
    #[serde(deserialize_with = "usual")]
    beside: Beside,
    #[serde(deserialize_with = "shown")]
    details: bool,
    #[serde(deserialize_with = "shown")]
    hours: bool,
    #[serde(deserialize_with = "shown")]
    days: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { unit: Unit::default(), beside: Beside::default(), details: true, hours: true, days: true }
    }
}

/// Jedna zmiana z Centrum: `{ "unit": "fahrenheit" }` albo `{ "hours": false }`.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Change {
    Unit(Unit),
    Beside(Beside),
    Details(bool),
    Hours(bool),
    Days(bool),
}

impl Options {
    pub fn set(&mut self, change: Change) {
        match change {
            Change::Unit(unit) => self.unit = unit,
            Change::Beside(beside) => self.beside = beside,
            Change::Details(on) => self.details = on,
            Change::Hours(on) => self.hours = on,
            Change::Days(on) => self.days = on,
        }
    }
}

fn usual<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(from: D) -> Result<T, D::Error> {
    lenient(from).map(Option::unwrap_or_default)
}

fn shown<'de, D: Deserializer<'de>>(from: D) -> Result<bool, D::Error> {
    Ok(lenient(from)?.unwrap_or(true))
}

pub fn options_from_file<'de, D: Deserializer<'de>>(from: D) -> Result<Options, D::Error> {
    usual(from)
}

/// Ostatnia odpowiedź Windows, żeby nie pytać o położenie przy każdej prognozie. Zapamiętujemy
/// też niepowodzenie: Windows potrafi się z nim ociągać kilkanaście sekund.
#[derive(Default)]
pub struct Located(Mutex<Option<(Instant, Result<Place, String>)>>);

/// Polskie miasta i większe zagraniczne (GeoNames): nazwa;szerokość;długość;ludność. Dzięki nim położenia nie trzeba
/// wysyłać nikomu tylko po to, żeby poznać jego nazwę.
const TOWNS: &str = include_str!("towns.csv");

/// Miasto, w którym albo obok którego leży punkt. Duże sięga dalej od swojego środka niż małe.
fn town(latitude: f64, longitude: f64) -> Option<&'static str> {
    let outside = |line: &'static str| {
        let mut parts = line.split(';');
        let name = parts.next()?;
        let [north, east, people] = [parts.next()?, parts.next()?, parts.next()?].map(|n| n.parse::<f64>().ok());
        let up = (north? - latitude) * 111.2;
        let side = (east? - longitude) * 111.2 * latitude.to_radians().cos();
        Some((up.hypot(side) - people?.sqrt() / 100.0, name))
    };
    let (distance, name) = TOWNS.lines().filter_map(outside).min_by(|a, b| a.0.total_cmp(&b.0))?;
    (distance < 20.0).then_some(name)
}

pub fn here(latitude: f64, longitude: f64) -> Place {
    let name = town(latitude, longitude).unwrap_or(words::pick("Moja lokalizacja", "My location")).into();
    Place { name, region: String::new(), latitude, longitude, auto: true }
}

/// Miejsce, w którym jest komputer, według usługi lokalizacji Windows.
pub fn locate(cache: &Located) -> Result<Place, String> {
    let mut last = cache.0.lock().unwrap();
    if let Some((at, answer)) = last.as_ref() {
        if at.elapsed() < if answer.is_ok() { LOCATION_FRESH } else { LOCATION_RETRY } {
            return answer.clone();
        }
    }
    let answer = position();
    *last = Some((Instant::now(), answer.clone()));
    answer
}

/// Na wyraźną prośbę człowieka pytamy od nowa, także zaraz po niepowodzeniu.
pub fn ask_windows(cache: &Located) -> Result<Place, String> {
    let answer = position();
    *cache.0.lock().unwrap() = Some((Instant::now(), answer.clone()));
    answer
}

fn position() -> Result<Place, String> {
    let _com = Com::new();
    let find = || {
        if Geolocator::RequestAccessAsync()?.get()? != GeolocationAccessStatus::Allowed {
            return Ok(None);
        }
        let locator = Geolocator::new()?;
        let [age, patience] = [30 * 60, 12].map(|s| TimeSpan { Duration: s * 10_000_000 });
        let found = locator.GetGeopositionAsyncWithAgeAndTimeout(age, patience)?.get()?;
        found.Coordinate()?.Point()?.Position().map(Some)
    };
    let position = find()
        .map_err(|e: windows::core::Error| {
            eprintln!("lokalizacja: {e:?}");
            words::pick("Windows nie ustalił położenia. Spróbuj ponownie albo wpisz miejscowość.", "Windows could not find your location. Try again or type a place.").to_string()
        })?
        .ok_or(words::pick("Lokalizacja jest wyłączona w Windows. Włącz ją w ustawieniach prywatności albo wpisz miejscowość.", "Location is turned off in Windows. Turn it on in the privacy settings or type a place."))?;
    Ok(here(position.Latitude, position.Longitude))
}

/// Ostatnia prognoza, wspólna dla wszystkich pasków i okna pogody.
#[derive(Default)]
pub struct Cache {
    last: Mutex<Option<(Instant, Place, Value)>>,
    /// Kiedy ostatnio zmienił się tylko wygląd.
    redrawn: Mutex<Option<Instant>>,
}

impl Cache {
    /// Zmienia się tylko wygląd, więc strony, które zaraz zapytają, mają dostać tę samą prognozę.
    pub fn redraw(&self) {
        *self.redrawn.lock().unwrap() = Some(Instant::now());
    }
}

/// Czy prognoza sprzed `age` wystarczy, gdy wygląd zmienił się `redrawn` temu.
fn enough(age: Duration, redrawn: Option<Duration>) -> bool {
    age < if redrawn.is_some_and(|since| since < REDRAW) { ENOUGH } else { FRESH }
}

/// Tyle czekamy na odpowiedź serwisu.
const PATIENCE: Duration = Duration::from_secs(20);

fn get(url: &str) -> Result<Value, String> {
    let _com = Com::new();
    let fetch = || {
        let uri = Uri::CreateUri(&HSTRING::from(url))?;
        // Windows nie radzi sobie z kompresją, której używa serwer prognoz (0x80072F8F).
        let filter = HttpBaseProtocolFilter::new()?;
        filter.SetAutomaticDecompression(false)?;
        // Bez granicy zawieszone połączenie trzymałoby pogodę na pasku do końca pracy programu.
        let (asked, since) = (HttpClient::Create(&filter)?.GetStringAsync(&uri)?, Instant::now());
        while asked.Status()? == AsyncStatus::Started {
            if since.elapsed() > PATIENCE {
                asked.Cancel()?;
                return Err(HRESULT::from_win32(ERROR_TIMEOUT.0).into());
            }
            thread::sleep(Duration::from_millis(30));
        }
        asked.GetResults()
    };
    let text = fetch().map_err(|e| {
        eprintln!("pogoda: {e:?}");
        words::pick("Brak połączenia z serwisem pogodowym", "No connection to the weather service").to_string()
    })?;
    serde_json::from_str(&text.to_string()).map_err(|_| words::pick("Serwis pogodowy odpowiedział błędnie", "The weather service replied wrongly").into())
}

pub fn search(query: &str) -> Result<Vec<Place>, String> {
    let query = query.trim();
    if query.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let name = Uri::EscapeComponent(&HSTRING::from(query)).map_err(|e| e.message())?;
    let url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={name}&count=6&language={}&format=json", words::code()
    );
    Ok(places(&get(&url)?))
}

fn places(answer: &Value) -> Vec<Place> {
    let found = answer["results"].as_array().map(Vec::as_slice).unwrap_or_default();
    found
        .iter()
        .filter_map(|r| {
            let parts = [&r["admin1"], &r["country"]];
            let region: Vec<&str> = parts.iter().filter_map(|p| p.as_str()).collect();
            Some(Place {
                name: r["name"].as_str()?.to_owned(),
                region: region.join(", "),
                latitude: r["latitude"].as_f64()?,
                longitude: r["longitude"].as_f64()?,
                auto: false,
            })
        })
        .collect()
}

pub fn forecast(cache: &Cache, place: &Place) -> Result<Value, String> {
    // Blokada na czas pobierania: kilka pasków pyta naraz, a wystarczy jedno zapytanie.
    let mut cached = cache.last.lock().unwrap();
    let redrawn = cache.redrawn.lock().unwrap().map(|at| at.elapsed());
    if let Some((at, known, data)) = cached.as_ref() {
        if known == place && enough(at.elapsed(), redrawn) {
            return Ok(data.clone());
        }
    }
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.2}&longitude={:.2}\
         &current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,is_day,wind_speed_10m\
         &hourly=temperature_2m,weather_code,is_day,precipitation_probability&forecast_hours=12\
         &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max\
         &forecast_days=7&timezone=auto",
        place.latitude, place.longitude
    );
    let fresh = get(&url).and_then(|data| match data["current"]["temperature_2m"].is_number() {
        true => Ok(data),
        false => Err(words::pick("Serwis pogodowy odpowiedział błędnie", "The weather service replied wrongly").into()),
    });
    match fresh {
        Ok(data) => {
            *cached = Some((Instant::now(), place.clone(), data.clone()));
            Ok(data)
        }
        // Bez sieci lepsza prognoza sprzed godziny niż sam błąd.
        Err(message) => cached.as_ref().filter(|(at, known, _)| known == place && at.elapsed() < STALE).map(|(_, _, data)| data.clone()).ok_or(message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Wymaga internetu, więc uruchamiany na życzenie: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn fetches_live_forecast() {
        let place = Place { name: "Warszawa".into(), region: String::new(), latitude: 52.23, longitude: 21.01, auto: false };
        let data = forecast(&Cache::default(), &place).unwrap();
        assert_eq!(data["daily"]["time"].as_array().unwrap().len(), 7);
        assert_eq!(data["hourly"]["time"].as_array().unwrap().len(), 12);
    }

    #[test]
    fn a_broken_setting_takes_no_other_with_it() {
        let read = |text: &str| options_from_file(&mut serde_json::Deserializer::from_str(text)).unwrap();
        let usual = Options::default();
        assert_eq!((usual.unit, usual.beside, usual.details, usual.hours, usual.days), (Unit::Celsius, Beside::Text, true, true, true));
        assert_eq!(read(r#"{ "unit": "kelvin", "beside": "rain", "details": "tak", "hours": false }"#), Options { beside: Beside::Rain, hours: false, ..usual.clone() });
        assert_eq!(read(r#"{ "unit": "fahrenheit", "beside": 7, "days": null }"#), Options { unit: Unit::Fahrenheit, ..usual.clone() });
        for broken in ["null", "[]", "3", "{}"] {
            assert_eq!(read(broken), usual, "{broken}");
        }
    }

    #[test]
    fn one_change_leaves_the_rest() {
        let mut options = Options::default();
        for change in [r#"{ "unit": "fahrenheit" }"#, r#"{ "beside": "nothing" }"#, r#"{ "days": false }"#] {
            options.set(serde_json::from_str(change).unwrap());
        }
        assert_eq!(serde_json::to_value(&options).unwrap(), serde_json::json!({ "unit": "fahrenheit", "beside": "nothing", "details": true, "hours": true, "days": false }));
        assert!(serde_json::from_str::<Change>(r#"{ "beside": "wind" }"#).is_err());
    }

    #[test]
    fn a_new_look_does_not_ask_for_a_new_forecast() {
        let minutes = |n: u64| Duration::from_secs(n * 60);
        assert!(enough(minutes(3), None) && !enough(minutes(4), None));
        assert!(enough(minutes(9), Some(Duration::ZERO)) && !enough(minutes(9), Some(REDRAW)));
        assert!(!enough(minutes(11), Some(Duration::ZERO))); // po uśpieniu komputera świeża prognoza jest ważniejsza
    }

    #[test]
    fn names_the_town_without_asking_anyone() {
        assert_eq!(town(52.23, 21.01), Some("Warszawa"));
        assert_eq!(town(52.17, 20.94), Some("Warszawa")); // obrzeża bliżej środka Piastowa i Raszyna
        assert_eq!(town(49.30, 19.95), Some("Zakopane"));
        assert_eq!(town(50.03, 21.98), Some("Rzeszów"));
        assert_eq!(town(48.85, 2.35), Some("Paryż"));
        assert_eq!(town(45.0, -30.0), None); // środek Atlantyku
        assert_eq!(here(45.0, -30.0).name, "Moja lokalizacja");
        assert!(TOWNS.lines().all(|line| line.split(';').count() == 4));
    }

    #[test]
    fn reads_places() {
        let answer = serde_json::json!({ "results": [
            { "name": "Łódź", "admin1": "łódzkie", "country": "Polska", "latitude": 51.77, "longitude": 19.47 },
            { "name": "Bez współrzędnych" }
        ]});
        let found = places(&answer);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].name.as_str(), found[0].region.as_str()), ("Łódź", "łódzkie, Polska"));
        assert!(places(&serde_json::json!({})).is_empty());
    }
}
