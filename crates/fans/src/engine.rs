//! Decyzje: ile obrotów dać, kiedy oddać wentylator i kiedy się wycofać.
//!
//! Wątpliwości rozstrzygamy na korzyść chłodzenia: gdy znika odczyt albo robi się za gorąco, wentylator idzie
//! na całość, a gdy nie da się nim sterować, wraca do automatu.

use crate::{journal::Journal, Driven, Fan, Hands, Reading, Rule, Sensor, Shown, Source, State, VERSION};
use std::{
    collections::HashMap,
    thread,
    time::{Duration, Instant},
};

/// Tyle odczytów z rzędu może się nie udać.
const PATIENCE: u32 = 2;
/// Chłodniej liczy się dopiero o tyle stopni, żeby drobne wahania nie zmieniały obrotów.
const COOLER: u8 = 3;
/// Po przegrzaniu obroty spadają dopiero, gdy jest o tyle stopni chłodniej.
const RELIEF: u8 = 10;
/// O mniejszą zmianę nie zawracamy sprzętowi głowy.
const STEP: u8 = 2;
/// Tyle ma być chłodno, zanim wentylator stanie. Inaczej ruszałby i stawał w kółko.
const CALM: Duration = Duration::from_secs(30);
/// Tyle razy w ciągu `CONTEST` ktoś może zmienić obroty po nas, zanim ustąpimy.
const PUSHES: usize = 3;
const CONTEST: Duration = Duration::from_secs(60);
/// To samo dla wentylatora, który wzięliśmy ręczny: tamten program mógł się po prostu rzadko odzywać.
const LONG_CONTEST: Duration = Duration::from_secs(15 * 60);
/// Tyle odczytów czekamy, zanim spróbujemy znowu po kłopocie albo po innym programie.
const LATER: u32 = 10;
const RETRIES: u32 = 3;
/// O tyle procent podnosimy dolną granicę wentylatorowi, który stanął.
const NUDGE: u8 = 15;

#[derive(Default)]
struct Drive {
    /// Temperatura, na którą odpowiadamy.
    heat: Option<u8>,
    /// Obroty, które ustawiliśmy; puste, gdy rządzi automat.
    set: Option<u8>,
    low_since: Option<Instant>,
    lost: u32,
    alarm: bool,
    /// Steruje inny program. Liczba to spokojne odczyty od tej pory.
    other: Option<u32>,
    /// Zabrany innemu programowi, bo zrobiło się za gorąco, i obroty, które tamten ustawił.
    borrowed: bool,
    theirs: Option<u8>,
    /// Wzięty ręczny, bo nikt go nie pilnował.
    claimed: bool,
    /// Ktoś się o niego upomniał, więc sami go już nie weźmiemy, dopóki człowiek nie włączy go jeszcze raz.
    contested: bool,
    pushes: Vec<Instant>,
    /// Sprzęt potrafi powtórzyć nam ustawione obroty, więc inna wartość znaczy, że ktoś je zmienił.
    echoes: bool,
    failures: u32,
    /// Tyle odczytów jeszcze czekamy po kłopocie i jaki to kłopot.
    pause: u32,
    trouble: String,
    /// Automat nie chce wziąć wentylatora z powrotem, więc go nie oddajemy.
    stuck: bool,
    /// Kiedyś się kręcił i ile odczytów z rzędu stoi przy naszych obrotach.
    spun: bool,
    still: u32,
    /// Poniżej tylu procent potrafi stanąć.
    floor: u8,
}

enum Goal {
    Speed(u8, Driven),
    Rest,
}

pub struct Engine {
    journal: Journal,
    drives: HashMap<String, Drive>,
}

impl Engine {
    pub fn new(journal: Journal) -> Self {
        Self { journal, drives: HashMap::new() }
    }

    /// Jeden odczyt i wszystko, co z niego wynika.
    pub fn tick(&mut self, source: &mut dyn Source, rules: &[Rule], now: Instant) -> State {
        let reading = source.read();
        let mut trouble = None;
        let fans = reading.fans.iter().map(|fan| {
            let drive = self.drives.entry(fan.id.clone()).or_default();
            drive.spun |= fan.rpm.is_some_and(|rpm| rpm > 0); // także wtedy, gdy kręci nim automat
            let Some(rule) = rules.iter().find(|rule| rule.fan == fan.id) else {
                (drive.other, drive.contested) = (None, false);
                if self.journal.holds(&fan.id) {
                    trouble = drive.let_go(source, &mut self.journal, fan).err().or(trouble.take());
                }
                return Shown { fan: fan.clone(), driven: None, wish: None };
            };
            let goal = drive.aim(fan, rule, &reading);
            let wish = drive.heat.map(|heat| rule.curve.at(heat));
            let driven = match goal {
                Some(_) if drive.waits(source, &self.journal, fan) => None,
                Some(_) if drive.yields(source, &mut self.journal, fan, now) => Some(Driven::Other),
                Some(goal) => drive.follow(goal, source, &mut self.journal, fan, now).unwrap_or_else(|message| {
                    trouble = Some(message);
                    drive.set.map(|_| Driven::Curve)
                }),
                None => None,
            };
            Shown { fan: fan.clone(), driven, wish }
        });
        let fans = fans.collect();
        State { version: VERSION, sensors: reading.sensors, fans, trouble, machine: None }
    }

    /// Wentylatory, które trzymamy.
    pub fn held(&self) -> Vec<String> {
        self.journal.taken()
    }

    /// Program, któremu ustąpiliśmy, się skończył, więc jego wentylatory można znowu wziąć.
    pub fn forgive(&mut self) {
        self.drives.values_mut().for_each(|drive| drive.contested = false);
    }

    /// Czy nie trzymamy już żadnego wentylatora.
    pub fn is_clear(&self) -> bool {
        self.journal.is_empty()
    }

    /// Oddaje wszystko, co trzymamy, także po poprzedniej usłudze, która nie zdążyła.
    pub fn give_back_all(&mut self, source: &mut dyn Source) {
        if self.is_clear() {
            return;
        }
        let reading = source.read();
        let alive = reading.sensors.iter().any(|sensor| sensor.heat.is_some());
        for id in self.journal.taken() {
            if alive && !reading.fans.iter().any(|fan| fan.id == id) {
                self.journal.give_back(&id); // karty nie ma już w komputerze
                continue;
            }
            let drive = self.drives.entry(id.clone()).or_default();
            let done = (0..RETRIES + 2).any(|turn| {
                thread::sleep(Duration::from_millis(if turn == 0 { 0 } else { 200 }));
                give_back(source, &mut self.journal, drive, &id).is_ok()
            });
            if !done {
                // Skoro automat go nie bierze, niech przynajmniej chłodzi. Wpis zostaje na następny raz.
                let _ = source.set(&id, 100);
            }
        }
    }
}

fn give_back(source: &mut dyn Source, journal: &mut Journal, drive: &mut Drive, fan: &str) -> Result<(), String> {
    match drive.theirs.filter(|_| drive.borrowed) {
        Some(speed) => source.restore(fan, speed).or_else(|_| source.release(fan))?,
        None => source.release(fan)?,
    }
    journal.give_back(fan);
    (drive.set, drive.low_since, drive.failures) = (None, None, 0);
    (drive.borrowed, drive.theirs, drive.claimed) = (false, None, false);
    drive.still = 0;
    Ok(())
}

impl Drive {
    /// Nikt już tym wentylatorem nie steruje, a krzywej do pilnowania nie ma. Gdy automat nie chce go wziąć,
    /// chłodzi na całość, dopóki się nie uda.
    fn let_go(&mut self, source: &mut dyn Source, journal: &mut Journal, fan: &Fan) -> Result<(), String> {
        if self.pause > 0 {
            self.pause -= 1;
            return Err(self.trouble.clone());
        }
        let Err(message) = give_back(source, journal, self, &fan.id) else { return Ok(()) };
        self.failures += 1;
        if self.failures >= RETRIES && source.set(&fan.id, fan.max).is_ok() {
            (self.set, self.pause, self.trouble) = (Some(fan.max), LATER, message.clone());
        }
        Err(message)
    }

    /// Czego chce krzywa i czy nie trzeba jej przebić.
    fn aim(&mut self, fan: &Fan, rule: &Rule, reading: &Reading) -> Option<Goal> {
        let find = |id: &String| reading.sensors.iter().find(|sensor| sensor.id == *id);
        let chosen: Vec<Option<&Sensor>> = rule.sensors.iter().map(find).collect();
        // Wentylator karty może słuchać procesora, ale przegrzać karty i tak nie może.
        let watched: Vec<Option<&Sensor>> = chosen.iter().copied().chain(fan.own.as_ref().map(find)).collect();

        let heat = |sensor: &Option<&Sensor>| sensor.and_then(|sensor| sensor.heat);
        self.lost = if watched.iter().all(|sensor| heat(sensor).is_some()) { 0 } else { self.lost.saturating_add(1) };
        let over = |relief: u8| watched.iter().flatten().any(|s| s.heat.is_some_and(|heat| heat.saturating_add(relief) >= s.hot));
        self.alarm = over(0) || self.alarm && (self.lost > 0 || over(RELIEF));

        let hottest = chosen.iter().filter_map(heat).max();
        self.heat = match (self.heat, hottest) {
            (Some(old), Some(new)) if new < old && old - new < COOLER => Some(old),
            (old, new) => new.or(old),
        };
        if self.stands(fan) || self.alarm || self.lost >= PATIENCE {
            return Some(Goal::Speed(fan.max, Driven::Full));
        }
        let wish = rule.curve.at(self.heat?);
        if wish < fan.min && fan.rest && !fan.pump && !self.stuck {
            return Some(Goal::Rest);
        }
        Some(Goal::Speed(wish.clamp(fan.min.max(self.floor), fan.max), Driven::Curve))
    }

    /// Czy wentylator, który przy nas się kręcił, stanął. Rozkręcamy go wtedy na całość, a potem nie schodzimy już tak nisko.
    fn stands(&mut self, fan: &Fan) -> bool {
        let Some(set) = self.set else { return false };
        match fan.rpm {
            Some(0) if self.spun => self.still += 1,
            Some(rpm) if rpm > 0 => self.still = 0,
            _ => {}
        }
        if self.still == PATIENCE + 1 {
            self.floor = self.floor.max(set.saturating_add(NUDGE)).min(fan.max);
        }
        self.still > PATIENCE
    }

    /// Czy trzeba jeszcze popatrzeć, kto trzyma wentylator. Pojedynczy pusty odczyt też niczego nie rozstrzyga.
    fn waits(&self, source: &dyn Source, journal: &Journal, fan: &Fan) -> bool {
        let idle = self.set.is_none() && self.other.is_none() && !self.alarm;
        idle && !journal.holds(&fan.id) && match fan.hands {
            Some(Hands::Manual) => source.stranger(&fan.id).is_none(),
            Some(Hands::Auto) => false,
            None => source.echoes(),
        }
    }

    /// Czy wentylator należy teraz do innego programu.
    fn yields(&mut self, source: &mut dyn Source, journal: &mut Journal, fan: &Fan, now: Instant) -> bool {
        let memory = if self.claimed { LONG_CONTEST } else { CONTEST };
        self.pushes.retain(|push| now.duration_since(*push) < memory);
        let manual = fan.hands == Some(Hands::Manual);
        let theirs = fan.target.map(|target| if fan.pump { target.max(fan.min) } else { target });
        if let Some(set) = self.set {
            let same = fan.target.map(|target| target.abs_diff(set) <= 1);
            self.echoes |= same == Some(true) || source.echoes();
            // Przy przegrzaniu nie czekamy na pewność, że odczyt powtarza nasze obroty: najwyżej wpiszemy je drugi raz.
            if fan.hands == Some(Hands::Auto) || (self.echoes || self.alarm) && same == Some(false) {
                // Tak samo wygląda powrót ze snu, więc najpierw po prostu ustawiamy jeszcze raz.
                self.set = None;
                self.pushes.push(now);
                self.borrowed &= manual;
                self.theirs = theirs.filter(|_| manual); // obroty z automatu nie są niczyim ustawieniem
            }
        } else if manual && !journal.holds(&fan.id) {
            // Ręczny, choć nie nasz.
            if !self.contested && source.stranger(&fan.id) == Some(false) {
                (self.other, self.claimed) = (None, true);
            } else {
                self.other.get_or_insert(0);
            }
        }
        if self.alarm {
            // Nasz czy cudzy, przegrzać niczego nie może. Cudzy po ostygnięciu wraca do tamtego programu.
            if self.other.take().is_some() {
                (self.borrowed, self.theirs) = (manual, theirs);
            }
            return false;
        }
        let fought = self.other.is_none() && self.pushes.len() > PUSHES;
        if self.borrowed || fought {
            self.pushes.clear();
            self.contested |= fought;
            self.borrowed |= self.claimed && manual; // wraca z obrotami, o które tamten się upomniał
            if give_back(source, journal, self, &fan.id).is_err() {
                return false; // nie dał się oddać, więc dalej za niego odpowiadamy
            }
            self.other = Some(0);
        }
        let Some(quiet) = &mut self.other else { return false };
        *quiet = match fan.hands {
            Some(Hands::Manual) => 0,
            None if source.echoes() => *quiet,
            _ => *quiet + 1,
        };
        if *quiet < LATER {
            return true;
        }
        (self.other, self.contested) = (None, false);
        false
    }

    fn follow(&mut self, goal: Goal, source: &mut dyn Source, journal: &mut Journal, fan: &Fan, now: Instant) -> Result<Option<Driven>, String> {
        if self.pause > 0 && !self.alarm {
            self.pause -= 1;
            return Err(self.trouble.clone());
        }
        let (speed, driven) = match goal {
            Goal::Speed(speed, driven) => {
                self.low_since = None;
                (speed, driven)
            }
            Goal::Rest if !journal.holds(&fan.id) => return Ok(Some(Driven::Auto)),
            Goal::Rest => {
                let since = *self.low_since.get_or_insert(now);
                if self.set.is_none() || now.duration_since(since) >= CALM {
                    return match give_back(source, journal, self, &fan.id) {
                        Ok(()) => Ok(Some(Driven::Auto)),
                        Err(message) => {
                            self.failures += 1;
                            self.stuck = self.failures >= RETRIES;
                            Err(message)
                        }
                    };
                }
                (fan.min, Driven::Curve)
            }
        };
        let edge = speed == fan.min || speed == fan.max;
        if self.set.is_some_and(|set| set == speed || !edge && set.abs_diff(speed) < STEP) {
            return Ok(Some(driven));
        }
        journal.take(&fan.id).map_err(|e| format!("Nie udało się zapisać, co zmieniamy: {e}"))?; // bez tłumaczenia
        match source.set(&fan.id, speed) {
            Ok(()) => {
                (self.set, self.failures) = (Some(speed), 0);
                Ok(Some(driven))
            }
            Err(message) => {
                self.failures += 1;
                // Lepszy fabryczny automat niż obroty, które stoją w miejscu, gdy robi się cieplej.
                // Wentylatora, którego nie da się oddać, pilnujemy bez przerwy.
                if (self.set.is_none() || self.failures >= RETRIES) && give_back(source, journal, self, &fan.id).is_ok() {
                    (self.pause, self.trouble) = (LATER, message.clone());
                }
                Err(message)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Curve;

    /// Udawana karta z dwoma wentylatorami i procesor.
    struct Card {
        core: Option<u8>,
        cpu: Option<u8>,
        /// Ręczne obroty; puste, gdy rządzi automat.
        manual: [Option<u8>; 2],
        calls: Vec<String>,
        deny_set: bool,
        deny_release: bool,
        pump: bool,
        rpm: Option<u32>,
    }

    impl Card {
        fn new(core: u8) -> Self {
            Self { core: Some(core), cpu: Some(40), manual: [None; 2], calls: vec![], deny_set: false, deny_release: false, pump: false, rpm: None }
        }
    }

    impl Source for Card {
        fn read(&mut self) -> Reading {
            let sensor = |id: &str, heat, hot| Sensor { id: id.into(), name: id.into(), heat, hot };
            let fan = |i: usize| Fan {
                id: format!("fan{i}"),
                name: format!("Wentylator {}", i + 1),
                device: "Karta".into(),
                pump: self.pump,
                min: 30,
                max: 100,
                rest: true,
                own: Some("core".into()),
                speed: self.manual[i],
                rpm: self.rpm,
                hands: Some(if self.manual[i].is_some() { Hands::Manual } else { Hands::Auto }),
                target: self.manual[i],
            };
            Reading { sensors: vec![sensor("core", self.core, 88), sensor("cpu", self.cpu, 95)], fans: vec![fan(0), fan(1)] }
        }

        fn set(&mut self, fan: &str, speed: u8) -> Result<(), String> {
            self.calls.push(format!("{fan}={speed}"));
            if self.deny_set {
                return Err("odmowa".into());
            }
            self.manual[usize::from(fan == "fan1")] = Some(speed);
            Ok(())
        }

        fn release(&mut self, fan: &str) -> Result<(), String> {
            self.calls.push(format!("{fan} wolny"));
            if self.deny_release {
                return Err("nie wraca".into());
            }
            self.manual[usize::from(fan == "fan1")] = None;
            Ok(())
        }
    }

    struct Scene {
        engine: Engine,
        card: Card,
        rules: Vec<Rule>,
        now: Instant,
    }

    impl Scene {
        fn new(core: u8) -> Self {
            Self::with(core, &["core"], Curve(vec![(30, 20), (50, 30), (60, 50), (80, 90)]))
        }

        fn with(core: u8, sensors: &[&str], curve: Curve) -> Self {
            let sensors = sensors.iter().map(|id| id.to_string()).collect();
            let rules = vec![Rule { fan: "fan0".into(), curve, sensors }];
            Self { engine: Engine::new(Journal::default()), card: Card::new(core), rules, now: Instant::now() }
        }

        fn tick(&mut self) -> Shown {
            self.now += Duration::from_millis(1500);
            self.engine.tick(&mut self.card, &self.rules, self.now).fans.remove(0)
        }

        fn at(&mut self, core: u8) -> Option<u8> {
            self.card.core = Some(core);
            self.tick();
            self.card.manual[0]
        }
    }

    #[test]
    fn follows_the_curve_and_ignores_small_changes() {
        let mut scene = Scene::new(60);
        assert_eq!((scene.tick().driven, scene.card.manual), (Some(Driven::Curve), [Some(50), None]));
        assert_eq!(scene.at(70), Some(70), "cieplej: od razu");
        assert_eq!([69, 68, 70, 69].map(|heat| scene.at(heat)), [Some(70); 4], "drobne wahania");
        assert_eq!(scene.at(67), Some(64));
        assert_eq!(scene.card.calls, ["fan0=50", "fan0=70", "fan0=64"], "drugiego wentylatora nikt nie rusza");
    }

    #[test]
    fn cool_card_gets_its_own_fan_back_after_a_while() {
        let mut scene = Scene::new(40);
        assert_eq!((scene.tick().driven, scene.card.calls.len()), (Some(Driven::Auto), 0), "chłodnej nie ruszamy");
        assert_eq!(scene.at(55), Some(40));
        assert_eq!(scene.at(45), Some(30), "najpierw najniższe obroty");
        for _ in 0..19 {
            assert_eq!(scene.tick().driven, Some(Driven::Curve));
        }
        assert_eq!((scene.tick().driven, scene.card.manual[0]), (Some(Driven::Auto), None));
        assert!(scene.engine.journal.taken().is_empty());
        assert_eq!(scene.at(55), Some(40), "i z powrotem");
    }

    #[test]
    fn a_pump_never_slows_below_its_lowest() {
        let mut scene = Scene::new(35);
        scene.card.pump = true;
        for _ in 0..60 {
            scene.tick();
        }
        assert_eq!(scene.card.calls, ["fan0=30"]);
    }

    #[test]
    fn a_fan_that_stops_gets_a_push_and_a_higher_floor() {
        let mut scene = Scene::with(40, &["core"], Curve(vec![(30, 30), (60, 50)]));
        scene.card.pump = true; // bez oddawania automatowi
        scene.card.rpm = Some(0);
        assert_eq!([0; 6].map(|_| scene.at(40)), [Some(37); 6], "nigdy się nie zgłosił, więc nic nie wiadomo");
        scene.card.rpm = Some(400);
        scene.tick();
        scene.card.rpm = Some(0);
        assert_eq!([0; 3].map(|_| scene.at(40)), [Some(37), Some(37), Some(100)]);
        scene.card.rpm = Some(900);
        assert_eq!([0; 2].map(|_| scene.at(40)), [Some(37 + NUDGE); 2], "już nie zwalnia tak bardzo");

        // Automat go zatrzymał, a nasze obroty nie wystarczyły, żeby ruszył.
        let mut scene = Scene::with(40, &["core"], Curve(vec![(30, 30), (60, 50)]));
        (scene.card.pump, scene.card.rpm) = (true, Some(700));
        let rules = std::mem::take(&mut scene.rules);
        scene.tick();
        (scene.rules, scene.card.rpm) = (rules, Some(0));
        assert_eq!([0; 4].map(|_| scene.at(40)), [Some(37), Some(37), Some(37), Some(100)]);
    }

    #[test]
    fn lost_reading_means_full_speed() {
        let mut scene = Scene::new(55);
        scene.tick();
        scene.card.core = None;
        assert_eq!((scene.tick().driven, scene.card.manual[0]), (Some(Driven::Curve), Some(40)), "raz się zdarza");
        assert_eq!((scene.tick().driven, scene.card.manual[0]), (Some(Driven::Full), Some(100)));
        assert_eq!(scene.at(55), Some(40), "odczyt wrócił");
        scene.rules[0].sensors = vec!["nie ma takiego".into()];
        scene.tick();
        assert_eq!(scene.tick().driven, Some(Driven::Full));
    }

    #[test]
    fn overheating_beats_the_curve_even_when_listening_to_something_else() {
        let lazy = Curve(vec![(20, 30), (100, 30)]);
        let mut scene = Scene::with(60, &["cpu"], lazy);
        scene.tick();
        assert_eq!(scene.card.manual[0], Some(30));
        assert_eq!(scene.at(88), Some(100));
        assert_eq!(scene.at(79), Some(100), "jeszcze za ciepło");
        scene.card.core = None;
        scene.tick();
        assert_eq!(scene.card.manual[0], Some(100), "bez odczytu nie odwołujemy alarmu");
        assert_eq!(scene.at(77), Some(30));
    }

    #[test]
    fn the_hottest_of_chosen_sensors_counts() {
        let mut scene = Scene::with(40, &["core", "cpu"], Curve(vec![(30, 20), (50, 30), (60, 50), (80, 90)]));
        scene.card.cpu = Some(70);
        scene.tick();
        assert_eq!(scene.card.manual[0], Some(70));
    }

    #[test]
    fn leaves_a_fan_that_someone_else_drives() {
        let mut scene = Scene::new(70);
        scene.card.manual[0] = Some(45);
        for _ in 0..20 {
            assert_eq!(scene.tick().driven, Some(Driven::Other));
        }
        assert!(scene.card.calls.is_empty() && scene.card.manual[0] == Some(45));
        scene.card.manual[0] = None; // tamten program skończył
        for _ in 0..LATER {
            scene.tick();
        }
        assert_eq!(scene.card.manual[0], Some(70));
    }

    #[test]
    fn gives_in_after_a_few_pushes_but_not_after_waking_up() {
        let mut scene = Scene::new(70);
        scene.tick();
        scene.tick();
        scene.card.manual[0] = None; // tak zostawia sen
        assert_eq!((scene.tick().driven, scene.card.manual[0]), (Some(Driven::Curve), Some(70)));
        for _ in 0..PUSHES {
            scene.card.manual[0] = Some(35);
            scene.tick();
        }
        assert_eq!(scene.tick().driven, Some(Driven::Other));
        assert!(scene.engine.journal.taken().is_empty());
    }

    #[test]
    fn overheating_beats_another_program_too() {
        let mut scene = Scene::new(70);
        scene.card.manual[0] = Some(35);
        assert_eq!(scene.tick().driven, Some(Driven::Other));
        assert_eq!((scene.at(88), scene.tick().driven), (Some(100), Some(Driven::Full)));
        for _ in 0..PUSHES + 2 {
            scene.card.manual[0] = Some(35); // tamten nie ustępuje
            assert_eq!((scene.tick().driven, scene.card.manual[0]), (Some(Driven::Full), Some(100)));
        }
        scene.card.core = Some(60);
        assert_eq!(scene.tick().driven, Some(Driven::Other), "chłodniej, więc znowu mu ustępujemy");
        assert_eq!((scene.engine.is_clear(), scene.card.manual[0]), (true, Some(35)));
    }

    #[test]
    fn a_stubborn_program_does_not_keep_a_hot_card_slow() {
        let mut scene = Scene::new(70);
        scene.card.manual[0] = Some(35);
        scene.tick();
        for _ in 0..PUSHES * 3 {
            assert_eq!(scene.at(88), Some(100));
            scene.card.manual[0] = Some(35); // zawsze przed naszym odczytem, więc własnej wartości nie widzimy nigdy
        }
    }

    #[test]
    fn a_borrowed_fan_returns_with_the_speed_of_its_owner() {
        let borrowed = || {
            let mut scene = Scene::new(70);
            scene.card.manual[0] = Some(45); // ustawił raz i więcej nie zagląda
            scene.tick();
            assert_eq!((scene.at(88), scene.at(88)), (Some(100), Some(100)));
            scene
        };
        let mut scene = borrowed();
        assert_eq!((scene.at(60), scene.engine.is_clear()), (Some(45), true));
        assert_eq!((scene.tick().driven, scene.card.manual[0]), (Some(Driven::Other), Some(45)));

        let mut scene = borrowed();
        scene.engine.give_back_all(&mut scene.card);
        assert_eq!((scene.card.manual[0], scene.engine.is_clear()), (Some(45), true), "także gdy kończymy w trakcie");

        let mut scene = borrowed();
        scene.card.manual[0] = None; // tamten program w międzyczasie się skończył
        assert_eq!((scene.at(88), scene.at(70), scene.tick().driven), (Some(100), Some(70), Some(Driven::Curve)));
    }

    #[test]
    fn a_fan_that_cannot_be_returned_is_still_driven() {
        let mut scene = Scene::new(70);
        scene.tick();
        scene.tick(); // karta powtórzyła nasze obroty, więc inne będą cudze
        scene.card.deny_release = true;
        for _ in 0..PUSHES * 3 {
            scene.card.manual[0] = Some(35);
            assert_eq!((scene.tick().driven, scene.card.manual[0]), (Some(Driven::Curve), Some(70)), "nie oddany, więc nasz");
        }
        scene.card.deny_set = true;
        for _ in 0..5 {
            scene.card.core = Some(88);
            scene.tick();
        }
        assert_eq!(scene.card.calls.iter().filter(|call| *call == "fan0=100").count(), 5, "próbujemy za każdym razem");
        scene.card.deny_set = false;
        assert_eq!((scene.tick().driven, scene.card.manual[0]), (Some(Driven::Full), Some(100)));
    }

    #[test]
    fn a_refused_change_returns_the_fan() {
        let mut scene = Scene::new(70);
        scene.card.deny_set = true;
        let state = scene.engine.tick(&mut scene.card, &scene.rules, scene.now);
        assert_eq!((state.trouble.as_deref(), state.fans[0].driven), (Some("odmowa"), None));
        for _ in 0..LATER {
            scene.tick();
        }
        assert_eq!(scene.card.calls, ["fan0=70", "fan0 wolny"], "nie próbujemy w kółko");
        scene.card.deny_set = false;
        scene.tick();
        assert_eq!(scene.card.manual[0], Some(70));

        scene.card.deny_set = true;
        assert_eq!(scene.at(80), Some(70));
        scene.tick();
        scene.tick();
        assert_eq!(scene.card.manual[0], None, "stojących obrotów nie zostawiamy");
    }

    #[test]
    fn a_card_that_does_not_take_its_fan_back_stays_with_us() {
        let mut scene = Scene::new(55);
        scene.tick();
        scene.card.deny_release = true;
        scene.card.core = Some(40);
        for _ in 0..40 {
            scene.tick();
        }
        assert_eq!((scene.card.manual[0], scene.tick().driven), (Some(30), Some(Driven::Curve)));
        assert_eq!(scene.at(80), Some(90), "dalej chłodzi");
        scene.engine.give_back_all(&mut scene.card);
        assert_eq!(scene.card.manual[0], Some(100), "na koniec lepiej za głośno niż za gorąco");
        assert_eq!(scene.engine.journal.taken(), ["fan0"], "następnym razem spróbujemy znowu");
    }

    #[test]
    fn a_fan_nobody_steers_cools_fully_until_the_card_takes_it() {
        let mut scene = Scene::new(55);
        scene.tick();
        assert_eq!(scene.card.manual[0], Some(40));
        (scene.card.deny_release, scene.rules) = (true, Vec::new());
        let mut told = Vec::new();
        for _ in 0..40 {
            scene.now += Duration::from_millis(1500);
            told.push(scene.engine.tick(&mut scene.card, &scene.rules, scene.now).trouble);
        }
        assert_eq!(scene.card.manual[0], Some(100), "bez krzywej i bez automatu nie wolno mu zostać na 40%");
        assert!(told.iter().all(|trouble| trouble.as_deref() == Some("nie wraca")), "i cały czas to widać");
        assert!(scene.card.calls.len() < 20, "nie męczymy karty co chwilę: {:?}", scene.card.calls);
        scene.card.deny_release = false;
        for _ in 0..=LATER {
            scene.tick();
        }
        assert_eq!((scene.card.manual[0], scene.engine.is_clear()), (None, true));
    }

    #[test]
    fn a_new_helper_cleans_up_after_a_dead_one() {
        let mut card = Card::new(60);
        card.manual[1] = Some(30);
        let mut journal = Journal::default();
        journal.take("fan1").unwrap();
        let mut engine = Engine::new(journal);
        engine.give_back_all(&mut card);
        assert_eq!((card.manual[1], engine.is_clear()), (None, true));

        let mut gone = Journal::default();
        gone.take("wyjęta karta/fan0").unwrap();
        let mut engine = Engine::new(gone);
        (card.core, card.cpu, card.deny_release) = (None, None, true);
        engine.give_back_all(&mut card);
        assert!(!engine.is_clear(), "sterownik jeszcze wstaje, więc nie wiadomo");
        card.core = Some(50);
        engine.give_back_all(&mut card);
        assert!(engine.is_clear(), "nie ma czego oddawać");
    }

    #[test]
    fn a_fan_without_a_rule_is_returned() {
        let mut scene = Scene::new(70);
        scene.tick();
        scene.rules.clear();
        assert_eq!((scene.tick().driven, scene.card.manual[0]), (None, None));
    }
}
