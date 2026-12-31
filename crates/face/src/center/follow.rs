//! Stan, który trzyma program, a dział pokazuje: numery pytań i zmian, dzięki którym spóźniona odpowiedź nie cofa ostatniego wyboru.
//! Obok to, czego nie wolno nikomu pokazać.

/// Jeden stan. Odpowiedź z numerem sprzed ostatniego wyboru już się nie liczy.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Follow {
    turn: u32,
    /// Ile zmian program jeszcze zapisuje.
    flying: u32,
}

impl Follow {
    /// Numer następnego pytania. `None`: zapytamy, gdy zmiana dojdzie, bo wcześniej przyszłoby jeszcze to, co było.
    pub fn ask(&mut self) -> Option<u32> {
        self.turn += 1;
        (self.flying == 0).then_some(self.turn)
    }
    /// Człowiek coś zmienił i prośba idzie do programu.
    pub fn change(&mut self) {
        self.turn += 1;
        self.flying += 1;
    }
    /// Zmiana doszła albo program odmówił. Oddaje numer pytania o to, co naprawdę zostało.
    pub fn done(&mut self) -> Option<u32> {
        self.flying = self.flying.saturating_sub(1);
        self.ask()
    }
    /// Czy przyjąć odpowiedź z tym numerem. Zero to stan, który program przysłał sam.
    pub fn takes(&mut self, turn: u32) -> bool {
        if turn == 0 {
            self.turn += 1;
            return self.flying == 0;
        }
        turn == self.turn && self.flying == 0
    }
}

/// To, co program trzyma, razem z numerami pytań. Na ekranie zmienia się od razu, a po odmowie wraca to, co naprawdę jest.
#[derive(Clone, PartialEq, Debug)]
pub struct Known<T> {
    pub now: Option<T>,
    pub follow: Follow,
}

impl<T> Default for Known<T> {
    fn default() -> Self {
        Known { now: None, follow: Follow::default() }
    }
}

impl<T> Known<T> {
    /// Odpowiedź albo zdarzenie. Zwraca, czy coś z niej przyjęto.
    pub fn hear(&mut self, turn: u32, now: Option<T>) -> bool {
        let good = self.follow.takes(turn);
        if good {
            self.now = now;
        }
        good
    }
    /// Zmienia to, co widać; prośbę wysyła ten, kto woła. Bez znanego stanu nie ma czego zmieniać.
    pub fn change(&mut self, change: impl FnOnce(&mut T)) -> bool {
        let Some(now) = &mut self.now else { return false };
        change(now);
        self.follow.change();
        true
    }
}

/// Klucz albo adres, którego nie wolno pokazać. Idzie z pola prosto do prośby i nigdzie się nie wypisze.
#[derive(Clone, PartialEq, Default, serde::Deserialize)]
#[serde(transparent)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("(tajne)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_answer_does_not_undo_the_last_choice() {
        let mut state = Follow::default();
        let first = state.ask().unwrap();
        state.change();
        assert!(!state.takes(first) && !state.takes(0));
        assert_eq!(state.ask(), None);
        state.change();
        assert_eq!(state.done(), None, "druga zmiana jeszcze w drodze");
        let last = state.done().unwrap();
        assert!(!state.takes(first) && state.takes(last) && state.takes(0));
        assert!(!state.takes(last), "to, co program przysłał sam, jest nowsze");
    }

    #[test]
    fn a_secret_is_never_printed() {
        assert!(!format!("{:?}", Some(Secret("zmyslony-klucz".into()))).contains("zmyslony"));
    }
}
