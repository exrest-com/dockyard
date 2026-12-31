//! Kogo teraz słychać i jak głośno. Sama logika, bez sprzętu: co 40 ms dostaje głośność obu stron i mówi, co z tego wynika.

/// Tyle milisekund między pomiarami.
pub const BEAT: f64 = 40.0;
/// Cichszy dźwięk to szum, a nie mowa.
const AUDIBLE: f32 = 0.012;
/// To samo dla mikrofonu, w którym zostaje trochę szumu.
const HEARD: f32 = 0.02;
/// Krótsza cisza to przerwa między słowami.
const PAUSE: f64 = 450.0;
/// Po takiej ciszy uciszona odpowiedź się skończyła i słychać następną.
const HUSHED: f64 = 900.0;
/// Tyle czekamy na odpowiedź, która przy wyciszaniu jeszcze nie zabrzmiała.
const UNHEARD: f64 = 3000.0;
/// Tyle mowy i wiadomo, że człowiek wchodzi w słowo, a nie kaszle.
const CUT_IN: f64 = 160.0;
/// Tyle głosu asystenta mogłoby wrócić z głośników mimo usuwania echa.
const ECHO: f32 = 0.3;
/// Dłużej nie ustępujemy: to albo OpenAI już umilkło, albo w mikrofonie słychać muzykę.
const YIELD: f64 = 2000.0;
/// Głośność asystenta, gdy człowiek mówi razem z nim.
const ASIDE: f32 = 0.12;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Beat {
    /// Słychać asystenta, słychać człowieka; tylko gdy coś się zmieniło.
    pub sound: Option<(bool, bool)>,
    /// Głośność do pokazania, 0–1.
    pub level: Option<f32>,
}

pub struct Flow {
    /// OpenAI słucha mikrofonu.
    on: bool,
    speaking: bool,
    hearing: bool,
    ours_at: f64,
    theirs_at: f64,
    /// Ile człowiek mówi już razem z asystentem.
    over: f64,
    /// Już ustąpiliśmy i czekamy na ciszę w mikrofonie.
    yielded: bool,
    aside: Option<f64>,
    hushed: Option<f64>,
    /// Uciszona odpowiedź już zabrzmiała.
    sounded: bool,
}

impl Flow {
    pub fn new() -> Self {
        let never = f64::NEG_INFINITY;
        Flow { on: false, speaking: false, hearing: false, ours_at: never, theirs_at: never, over: 0.0, yielded: false, aside: None, hushed: None, sounded: false }
    }

    pub fn mic(&mut self, on: bool) {
        self.on = on;
    }

    /// Dźwięk sprzed chwili liczy się jako usłyszany: to tę odpowiedź uciszamy.
    pub fn hush(&mut self, now: f64, on: bool) {
        self.hushed = on.then_some(now);
        self.sounded = self.theirs_at > now - HUSHED;
    }

    /// Jak głośno grać asystenta.
    pub fn gain(&self) -> f32 {
        match (self.hushed, self.aside) {
            (Some(_), _) => 0.0,
            (_, Some(_)) => ASIDE,
            _ => 1.0,
        }
    }

    /// Czy asystenta było słychać przed chwilą. Bez usuwania echa mikrofon musi wtedy milczeć.
    pub fn plays(&self, now: f64) -> bool {
        now - self.theirs_at < PAUSE
    }

    pub fn beat(&mut self, now: f64, theirs: f32, ours: f32) -> Beat {
        if theirs > AUDIBLE {
            self.theirs_at = now;
            self.sounded |= self.hushed.is_some();
        }
        if ours > HEARD {
            self.ours_at = now;
        }
        // Stop przed pierwszym dźwiękiem też ma uciszyć, więc sama cisza od razu nie wystarcza.
        if self.hushed.is_some_and(|at| if self.sounded { now - self.theirs_at > HUSHED } else { now - at > UNHEARD }) {
            self.hushed = None;
        }
        let spoken = now - self.ours_at < PAUSE;
        // OpenAI samo przestaje mówić, gdy usłyszy człowieka, ale po dobrej sekundzie. Tu ustępujemy mu od razu,
        // a po fałszywym alarmie głos po prostu wraca.
        let together = self.plays(now) && ours > HEARD.max(theirs * ECHO);
        self.over = if together { self.over + BEAT } else { (self.over - BEAT).max(0.0) };
        self.yielded &= spoken;
        let turn = self.aside.map_or(self.over >= CUT_IN && !self.yielded, |at| !spoken || now - at > YIELD);
        if turn {
            self.aside = if self.aside.is_some() { None } else { Some(now) };
            self.yielded = true;
        }
        let audible = self.hushed.is_none() && self.aside.is_none() && self.plays(now);
        let sound = (audible != self.speaking || spoken != self.hearing).then_some((audible, spoken));
        (self.speaking, self.hearing) = (audible, spoken);
        // Dopóki mikrofon jest wyciszony, słucha ten komputer i to on pokazuje głośność.
        let level = (self.on || self.speaking).then(|| visible(if self.speaking { theirs } else { ours }));
        Beat { sound, level }
    }
}

/// Zwykła mowa ma wypełniać skalę, a szept być widoczny.
fn visible(loudness: f32) -> f32 {
    if loudness < 0.004 { 0.0 } else { (loudness * 7.0).powf(0.6).min(1.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Przeżywa `ms` przy stałej głośności i oddaje, co się po drodze zmieniło.
    fn live(flow: &mut Flow, now: &mut f64, ms: f64, theirs: f32, ours: f32) -> Vec<(bool, bool)> {
        let end = *now + ms;
        let mut told = Vec::new();
        while *now < end {
            *now += BEAT;
            told.extend(flow.beat(*now, theirs, ours).sound);
        }
        told
    }

    #[test]
    fn short_pause_does_not_end_speech() {
        let (mut flow, mut now) = (Flow::new(), 0.0);
        assert_eq!(live(&mut flow, &mut now, 400.0, 0.2, 0.0), [(true, false)]);
        assert_eq!(live(&mut flow, &mut now, 300.0, 0.0, 0.0), []);
        assert_eq!(live(&mut flow, &mut now, 400.0, 0.2, 0.0), []);
        assert_eq!(live(&mut flow, &mut now, 600.0, 0.0, 0.0), [(false, false)]);
        assert_eq!(live(&mut flow, &mut now, 200.0, 0.0, 0.1), [(false, true)]);
    }

    #[test]
    fn assistant_steps_aside_when_a_person_cuts_in_and_comes_back() {
        let (mut flow, mut now) = (Flow::new(), 0.0);
        live(&mut flow, &mut now, 400.0, 0.2, 0.0);
        live(&mut flow, &mut now, 80.0, 0.2, 0.1);
        assert_eq!(flow.gain(), 1.0, "kaszlnięcie");
        live(&mut flow, &mut now, 200.0, 0.2, 0.1);
        assert_eq!(flow.gain(), ASIDE);
        live(&mut flow, &mut now, 600.0, 0.2, 0.0);
        assert_eq!(flow.gain(), 1.0, "człowiek umilkł, a asystent mówi dalej");
        live(&mut flow, &mut now, 400.0, 0.2, 0.05);
        assert_eq!(flow.gain(), 1.0, "cichsze niż to, co mogło wrócić z głośnika");
    }

    #[test]
    fn music_in_the_microphone_does_not_silence_for_long() {
        let (mut flow, mut now) = (Flow::new(), 0.0);
        live(&mut flow, &mut now, 400.0, 0.2, 0.1);
        assert_eq!(flow.gain(), ASIDE);
        live(&mut flow, &mut now, 2100.0, 0.2, 0.1);
        assert_eq!(flow.gain(), 1.0);
        live(&mut flow, &mut now, 2000.0, 0.2, 0.1);
        assert_eq!(flow.gain(), 1.0, "drugi raz dopiero po ciszy");
    }

    #[test]
    fn hush_lasts_until_that_answer_ends() {
        let (mut flow, mut now) = (Flow::new(), 0.0);
        live(&mut flow, &mut now, 400.0, 0.2, 0.0);
        flow.hush(now, true);
        assert_eq!(live(&mut flow, &mut now, 800.0, 0.2, 0.0), [(false, false)]);
        assert_eq!(flow.gain(), 0.0);
        live(&mut flow, &mut now, 1000.0, 0.0, 0.0);
        assert_eq!(flow.gain(), 1.0);
        // Uciszona, zanim zabrzmiała.
        live(&mut flow, &mut now, 1000.0, 0.0, 0.0);
        flow.hush(now, true);
        live(&mut flow, &mut now, 2000.0, 0.0, 0.0);
        assert_eq!(flow.gain(), 0.0);
        live(&mut flow, &mut now, 1200.0, 0.0, 0.0);
        assert_eq!(flow.gain(), 1.0);
        flow.hush(now, true);
        flow.hush(now, false);
        assert_eq!(flow.gain(), 1.0);
    }

    #[test]
    fn level_comes_from_the_one_who_speaks() {
        let mut flow = Flow::new();
        assert_eq!(flow.beat(40.0, 0.0, 0.1).level, None, "mikrofon jeszcze nie dla OpenAI");
        flow.mic(true);
        assert_eq!(flow.beat(80.0, 0.0, 0.0).level, Some(0.0));
        assert!(flow.beat(120.0, 0.0, 0.1).level.unwrap() > 0.5);
        assert_eq!(flow.beat(160.0, 0.5, 0.0).level, Some(1.0));
    }
}
