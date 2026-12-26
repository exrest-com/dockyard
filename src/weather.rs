//! Pogoda z Open-Meteo: bez konta i klucza. Wysyłamy tylko współrzędne wybranej miejscowości.

use crate::shell::Com;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use windows::{
    core::HSTRING,
    Devices::Geolocation::{GeolocationAccessStatus, Geolocator},
    Foundation::{TimeSpan, Uri},
    Web::Http::{Filters::HttpBaseProtocolFilter, HttpClient},
};

const FRESH: Duration = Duration::from_secs(4 * 60); // krócej niż przerwa między pytaniami paska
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
pub struct Cache(Mutex<Option<(Instant, Place, Value)>>);

fn get(url: &str) -> Result<Value, String> {
    let _com = Com::new();
    let fetch = || {
        let uri = Uri::CreateUri(&HSTRING::from(url))?;
        // Windows nie radzi sobie z kompresją, której używa serwer prognoz (0x80072F8F).
        let filter = HttpBaseProtocolFilter::new()?;
        filter.SetAutomaticDecompression(false)?;
        HttpClient::Create(&filter)?.GetStringAsync(&uri)?.get()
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
    let mut cached = cache.0.lock().unwrap();
    if let Some((at, known, data)) = cached.as_ref() {
        if known == place && at.elapsed() < FRESH {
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
    let data = get(&url)?;
    if !data["current"]["temperature_2m"].is_number() {
        return Err(words::pick("Serwis pogodowy odpowiedział błędnie", "The weather service replied wrongly").into());
    }
    *cached = Some((Instant::now(), place.clone(), data.clone()));
    Ok(data)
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
