//! Wyspa: pasek zebrany w pigułkę na środku górnej krawędzi (`bar.island` w stylu). Nie zabiera miejsca oknom, a gdy
//! jakieś na nią wejdzie, zostaje sam zegar. Okno paska jest wtedy dużo większe od pigułki i przycięte do tego, co widać:
//! dzięki temu nic przy zmianie kształtu nie miga. Okienka otwierają się dokładnie na niej i z niej wyrastają, a Start
//! znosi ją na swój dół. Kształt podaje pasek (`face::panel`), bo tylko on zna szerokość tego, co w pigułce stoi.

use crate::{bars, config::Store, faces, taskbar::Taskbar, win::{self, Screen}, Popup};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashMap, sync::Mutex, time::Duration};
use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::{HWND, RECT};

/// Odległość pigułki i okienek od górnej krawędzi ekranu, w pikselach logicznych. Tyle samo jest w `face::panel::pill` i `face::popup`.
pub const DROP: f64 = 10.0;
/// Start w wyspie. Jest w nim miejsce na pigułkę, więc z nim rośnie też okno paska.
pub const START: (f64, f64) = (660.0, 470.0);
/// Okno paska: najszersza pigułka, także rozwinięta na jeden bok, i Start z zapasem na cień.
pub const SIZE: (f64, f64) = (1400.0, DROP + START.1 + 10.0);
/// Tyle okienko wraca do pigułki, zanim zniknie jego okno. Trochę dłużej niż `SHUT` w `face::popup`.
pub const FADE: Duration = Duration::from_millis(240);

/// Miejsce pigułki, liczone od środka ekranu i jego górnej krawędzi, w pikselach CSS.
#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
pub struct Shape {
    width: f64,
    height: f64,
    top: f64,
    /// O tyle rozwinięta stoi z boku od środka: rozwija się wokół tego, co było w niej widać.
    aside: f64,
    /// Szerokość w spoczynku. Według niej szukamy cudzych okien, bo sam zegar jest węższy i mrugałby na zmianę z całością.
    rest: f64,
    /// Wysokość w spoczynku, z tego samego powodu.
    tall: f64,
    /// Co widać i gdzie działa mysz: lewa, górna, prawa i dolna granica. W ruchu obejmuje oba miejsca.
    reach: (f64, f64, f64, f64),
    /// Pigułka właśnie leci nad Startem i nie może zabierać mu kliknięć.
    flying: bool,
}

/// Zanim pasek się odezwie.
const FIRST: Shape = Shape { width: 300.0, height: 40.0, top: DROP, aside: 0.0, rest: 300.0, tall: 40.0, reach: (-158.0, 0.0, 158.0, 58.0), flying: false };

#[derive(Default)]
struct Pill {
    shape: Option<Shape>,
    /// Gdzie w pasku są okładka i godzina, które przelatują do okienek.
    marks: Value,
    /// Miejsce i skala okna, o ile stoi teraz jako wyspa.
    stands: Option<(RECT, f64)>,
    covered: bool,
    hwnd: isize,
}

#[derive(Default)]
pub struct Pills {
    pills: Mutex<HashMap<String, Pill>>,
    /// Okienko, które wyrosło z pigułki: etykieta jej paska, które to i jego rozmiar.
    grown: Mutex<Option<(String, Popup, (f64, f64))>>,
}

/// Skąd okienko wyrasta: pigułka względem środka i górnego brzegu jego karty.
#[derive(Clone, Serialize)]
pub struct Seed {
    width: f64,
    height: f64,
    top: f64,
    aside: f64,
    /// Tak szeroka będzie, zanim okienko do niej wróci.
    rest: f64,
    marks: Value,
}

#[derive(Clone, Serialize)]
pub struct Open {
    name: Popup,
    width: f64,
    height: f64,
}

/// Czy pasek jest teraz wyspą.
pub fn is_on(app: &AppHandle) -> bool {
    app.state::<Taskbar>().raised() && app.state::<Store>().peek(|config| config.look.style().bar.island)
}

/// Czy pasek jest wyspą i nic z niej teraz nie wyrosło.
pub fn is_alone(app: &AppHandle) -> bool {
    is_on(app) && app.state::<Pills>().grown.lock().unwrap().is_none()
}

/// Czy to okienko wyrasta z pigułki. Wybór programu należy do doku, a Launchpad zajmuje cały ekran.
pub fn grows(popup: Popup) -> bool {
    !matches!(popup, Popup::Picker | Popup::Launchpad)
}

/// Rozmiar okienka w wyspie; reszta ma ten sam co zawsze.
pub fn size(popup: Popup, usual: (f64, f64)) -> (f64, f64) {
    match popup {
        Popup::Start => START,
        Popup::Music => (430.0, 420.0),
        Popup::Calendar => (690.0, 560.0),
        Popup::Quick => (400.0, usual.1),
        _ => usual,
    }
}

/// Miejsce okna paska na tym monitorze.
pub fn window(screen: &Screen) -> RECT {
    let px = |v: f64| (v * screen.scale).round() as i32;
    let monitor = screen.monitor;
    let middle = (monitor.left + monitor.right) / 2;
    let half = px(SIZE.0 / 2.0).min((monitor.right - monitor.left) / 2);
    RECT { left: middle - half, top: monitor.top, right: middle + half, bottom: (monitor.top + px(SIZE.1)).min(monitor.bottom) }
}

/// Prostokąt o takich granicach od środka okna i jego góry.
fn within(area: &RECT, scale: f64, (left, top, right, bottom): (f64, f64, f64, f64)) -> RECT {
    let middle = (area.left + area.right) / 2;
    let (low, high) = (|v: f64| (v * scale).floor() as i32, |v: f64| (v * scale).ceil() as i32);
    RECT { left: middle + low(left), top: area.top + low(top).max(0), right: middle + high(right), bottom: area.top + high(bottom) }
}

/// Przycina okno paska do tego, co na nim teraz widać, albo oddaje mu całą powierzchnię. Tylko na wątku okien i bez blokady w ręku:
/// Windows czeka przy tym na wątek, do którego okno należy, a on może właśnie czekać na tę blokadę. Kształt czytamy dopiero tu,
/// więc dwa przycięcia się nie wyprzedzą.
fn trim(app: &AppHandle, label: &str) {
    let Some((hwnd, seen)) = app.state::<Pills>().seen(label) else { return };
    let hwnd = HWND(hwnd as *mut _);
    match seen {
        Some((seen, flying)) => {
            win::set_click_through(hwnd, flying);
            win::clip(hwnd, &seen);
        }
        None => {
            win::set_click_through(hwnd, false);
            win::unclip(hwnd);
        }
    }
}

/// To samo z innego wątku.
pub fn trim_soon(app: &AppHandle, label: &str) {
    let (here, label) = (app.clone(), label.to_owned());
    faces::post(app, move |_| trim(&here, &label));
}

impl Pills {
    /// Okno paska stoi w tym miejscu jako wyspa. Zwraca, czy to coś nowego i trzeba je przyciąć (`trim_soon`).
    pub fn stand(&self, label: &str, hwnd: HWND, area: RECT, scale: f64) -> bool {
        let mut pills = self.pills.lock().unwrap();
        let pill = pills.entry(label.to_owned()).or_default();
        pill.hwnd = hwnd.0 as isize;
        pill.stands.replace((area, scale)) != Some((area, scale))
    }

    /// Pasek jest znowu zwykłym pasem i działa na całej szerokości. Zwraca to samo co `stand`.
    /// O tym, że nikt go już nie zasłania, powie paskowi `cover`.
    pub fn leave(&self, label: &str) -> bool {
        self.pills.lock().unwrap().get_mut(label).is_some_and(|pill| pill.stands.take().is_some())
    }

    /// Okno paska, to, co z niego widać (współrzędne okna), i czy przepuszcza kliknięcia. Bez granic, gdy nie jest wyspą.
    fn seen(&self, label: &str) -> Option<(isize, Option<(RECT, bool)>)> {
        let pills = self.pills.lock().unwrap();
        let pill = pills.get(label).filter(|pill| pill.hwnd != 0)?;
        let seen = pill.stands.map(|(area, scale)| {
            let shape = pill.shape.unwrap_or(FIRST);
            let RECT { left, top, right, bottom } = within(&area, scale, shape.reach);
            (RECT { left: left - area.left, top: top - area.top, right: right - area.left, bottom: bottom - area.top }, shape.flying)
        });
        Some((pill.hwnd, seen))
    }

    /// Miejsce pigułki w spoczynku na ekranie.
    pub fn rest(&self, label: &str, area: &RECT, scale: f64) -> RECT {
        let shape = self.shape(label);
        within(area, scale, (-shape.rest / 2.0, DROP, shape.rest / 2.0, DROP + shape.tall))
    }

    /// Miejsce, które pigułka zajmuje teraz, o ile pasek jest wyspą.
    pub fn now(&self, label: &str) -> Option<RECT> {
        let pills = self.pills.lock().unwrap();
        let pill = pills.get(label)?;
        let (area, scale) = pill.stands?;
        let Shape { width, height, top, aside, .. } = pill.shape.unwrap_or(FIRST);
        Some(within(&area, scale, (aside - width / 2.0, top, aside + width / 2.0, top + height)))
    }

    /// To samo dla okna, którego etykiety pytający nie zna.
    pub fn of(&self, hwnd: isize) -> Option<RECT> {
        let label = self.pills.lock().unwrap().iter().find(|(_, pill)| pill.hwnd == hwnd).map(|(label, _)| label.clone())?;
        self.now(&label)
    }

    /// Zapamiętuje, czy na pigułkę weszło czyjeś okno. Zwraca, czy to coś nowego.
    pub fn cover(&self, label: &str, covered: bool) -> bool {
        self.pills.lock().unwrap().get_mut(label).is_some_and(|pill| std::mem::replace(&mut pill.covered, covered) != covered)
    }

    /// Czy pigułka tego paska leży teraz na dole Startu i ma być nad nim.
    pub fn sunk(&self, label: &str) -> bool {
        self.grown.lock().unwrap().as_ref().is_some_and(|(whose, popup, _)| whose == label && *popup == Popup::Start)
    }

    fn shape(&self, label: &str) -> Shape {
        self.pills.lock().unwrap().get(label).and_then(|pill| pill.shape).unwrap_or(FIRST)
    }

    fn seed(&self) -> Option<Seed> {
        let grown = self.grown.lock().unwrap().clone();
        let (label, ..) = grown?;
        let shape = self.shape(&label);
        let marks = self.pills.lock().unwrap().get(&label).map_or(Value::Null, |pill| pill.marks.clone());
        Some(Seed { width: shape.width, rest: shape.rest, height: shape.height, top: shape.top - DROP, aside: shape.aside, marks })
    }
}

/// Pasek na tym monitorze.
fn panel(app: &AppHandle, screen: &Screen) -> Option<(String, HWND)> {
    (0..).map(|index| format!("panel-{index}")).map_while(|label| Some((faces::hwnd(app, &label)?, label))).find_map(|(hwnd, label)| (win::screen_of(hwnd)?.monitor == screen.monitor).then_some((label, hwnd)))
}

/// Okienko stoi już na pigułce i zaraz się pokaże. `size` to jego karta. Zwraca, skąd ma wyrosnąć.
pub fn grow(app: &AppHandle, popup: Popup, screen: &Screen, size: (f64, f64)) -> Option<Seed> {
    let (label, _) = panel(app, screen)?;
    let pills = app.state::<Pills>();
    let before = pills.grown.lock().unwrap().replace((label.clone(), popup, size));
    // To samo okienko o kimś innym przechodzi na drugi monitor bez zamykania, a tamta pigułka ma wrócić na swoje miejsce.
    if let Some((other, ..)) = before.filter(|(other, ..)| *other != label) {
        bars::grown(app, &other, None);
    }
    // Pigułka zaraz się pod okienkiem zwinie, a wyrosnąć ma z takiej, jaką widać.
    let seed = pills.seed();
    bars::grown(app, &label, Some(&Open { name: popup, width: size.0, height: size.1 }));
    crate::openbot::notice::stand(app);
    seed
}

/// Start właśnie wyszedł na wierzch, a pigułka ma leżeć na nim.
pub fn float(app: &AppHandle, screen: &Screen) {
    if let Some((label, hwnd)) = panel(app, screen).filter(|(label, _)| app.state::<Pills>().sunk(label)) {
        if app.state::<Taskbar>().shown.lock().unwrap().contains(&label) {
            win::raise(hwnd);
        }
    }
}

/// To okienko się zamyka. Zwraca, ile potrwa jego powrót do pigułki, o ile z niej wyrosło i nie zdążyło już wyrosnąć inne.
pub fn shrink(app: &AppHandle, popup: Popup) -> Option<Duration> {
    let (label, ..) = app.state::<Pills>().grown.lock().unwrap().take_if(|(_, open, _)| *open == popup)?;
    bars::grown(app, &label, None);
    crate::openbot::notice::stand(app);
    Some(FADE)
}

/// Pasek podaje kształt przed każdą zmianą, a potem jeszcze raz, już bez zapasu na ruch. Tylko na wątku okien.
pub fn reshape(app: &AppHandle, label: &str, shape: &face::panel::Shape, marks: &face::panel::Marks) {
    let (Ok(shape), Ok(marks)) = (serde_json::to_value(shape).and_then(serde_json::from_value::<Shape>), serde_json::to_value(marks)) else { return };
    let stands = {
        let state = app.state::<Pills>();
        let mut pills = state.pills.lock().unwrap();
        let pill = pills.entry(label.to_owned()).or_default();
        (pill.shape, pill.marks) = (Some(shape), marks);
        pill.stands.is_some()
    };
    if stands {
        trim(app, label);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(left: i32, width: i32, scale: f64) -> Screen {
        let monitor = RECT { left, top: 0, right: left + width, bottom: 1440 };
        Screen { monitor, work: monitor, scale }
    }

    #[test]
    fn the_window_stands_in_the_middle_and_fits_the_monitor() {
        assert_eq!(window(&screen(2560, 2560, 1.0)), RECT { left: 3140, top: 0, right: 4540, bottom: 490 });
        assert_eq!(window(&screen(0, 2560, 1.5)), RECT { left: 230, top: 0, right: 2330, bottom: 735 });
        assert_eq!(window(&screen(0, 1024, 1.0)), RECT { left: 0, top: 0, right: 1024, bottom: 490 });
    }

    /// Start stoi `DROP` pod krawędzią i cały mieści się w oknie paska razem z cieniem.
    #[test]
    fn a_sunk_pill_has_room() {
        assert!(SIZE.1 >= DROP + START.1 && SIZE.0 >= START.0);
        assert_eq!(size(Popup::Start, (1.0, 1.0)), START);
        assert_eq!(size(Popup::Tray, (1.0, 2.0)), (1.0, 2.0));
        assert!(!grows(Popup::Launchpad) && !grows(Popup::Picker) && grows(Popup::Github));
    }

    #[test]
    fn a_pill_is_measured_from_the_middle() {
        let area = RECT { left: 100, top: 0, right: 1340, bottom: 490 };
        assert_eq!(within(&area, 1.0, (-46.0, 5.0, 46.0, 35.0)), RECT { left: 674, top: 5, right: 766, bottom: 35 });
        assert_eq!(within(&area, 1.5, (-10.0, -4.0, 10.0, 10.0)), RECT { left: 705, top: 0, right: 735, bottom: 15 });

        let pills = Pills::default();
        assert_eq!(pills.now("panel-0"), None);
        pills.pills.lock().unwrap().insert("panel-0".into(), Pill { stands: Some((area, 1.0)), shape: Some(Shape { width: 92.0, height: 30.0, top: 5.0, rest: 400.0, tall: 36.0, ..FIRST }), ..Pill::default() });
        assert_eq!(pills.now("panel-0"), Some(RECT { left: 674, top: 5, right: 766, bottom: 35 }));
        pills.pills.lock().unwrap().get_mut("panel-0").unwrap().shape = Some(Shape { width: 700.0, aside: 60.0, rest: 400.0, tall: 36.0, ..FIRST });
        assert_eq!(pills.now("panel-0"), Some(RECT { left: 430, top: 10, right: 1130, bottom: 50 }), "rozwinięta stoi z boku");
        // Zwinięta czy nie, cudzych okien szuka w tym samym miejscu, więc nie zmienia zdania od samego zwinięcia.
        assert_eq!(pills.rest("panel-0", &area, 1.0), RECT { left: 520, top: 10, right: 920, bottom: 46 });
        assert!(pills.cover("panel-0", true) && !pills.cover("panel-0", true) && pills.pills.lock().unwrap()["panel-0"].covered);
    }

    /// Pasek mówi o zmianie tylko raz, a okno wychodzi z wyspy z całą swoją powierzchnią.
    #[test]
    fn a_window_is_cut_only_after_a_change() {
        let (pills, hwnd) = (Pills::default(), HWND(7 as *mut _));
        let area = RECT { left: 100, top: 0, right: 1340, bottom: 490 };
        assert!(!pills.leave("panel-0") && pills.seen("panel-0").is_none());
        assert!(pills.stand("panel-0", hwnd, area, 1.0) && !pills.stand("panel-0", hwnd, area, 1.0) && pills.stand("panel-0", hwnd, area, 1.5));
        assert_eq!(pills.seen("panel-0"), Some((7, Some((RECT { left: 383, top: 0, right: 857, bottom: 87 }, false)))));
        // Zasłonięty pasek po wyjściu z wyspy nadal pamięta, co wie pasek, więc `cover` powie jej o zmianie.
        assert!(pills.cover("panel-0", true) && pills.leave("panel-0") && !pills.leave("panel-0") && pills.cover("panel-0", false));
        assert_eq!(pills.seen("panel-0"), Some((7, None)));
    }

    #[test]
    fn a_popup_grows_from_the_pill_it_covers() {
        let pills = Pills::default();
        assert!(pills.seed().is_none() && !pills.sunk("panel-0"));
        *pills.grown.lock().unwrap() = Some(("panel-0".into(), Popup::Music, (430.0, 300.0)));
        pills.pills.lock().unwrap().insert("panel-0".into(), Pill { shape: Some(Shape { width: 560.0, top: 5.0, ..FIRST }), ..Pill::default() });
        let seed = pills.seed().unwrap();
        assert_eq!((seed.width, seed.top), (560.0, -5.0)); // co wystaje poza kartę, ucina widok
        assert!(!pills.sunk("panel-0"));
        *pills.grown.lock().unwrap() = Some(("panel-0".into(), Popup::Start, START));
        assert!(pills.sunk("panel-0") && !pills.sunk("panel-1"));
    }
}
