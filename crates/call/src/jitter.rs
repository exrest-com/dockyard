//! Paczki dźwięku przychodzą z sieci nierówno i nie po kolei. Tu czekają chwilę, żeby grać równo.

use std::collections::BTreeMap;

/// Tyle paczek (po 20 ms) czeka, zanim zaczniemy grać.
const START: usize = 3;
/// Więcej to już zbędne opóźnienie: w ciszy nadmiar się pomija, a ponad `MOST` zawsze.
const ENOUGH: usize = 8;
const MOST: usize = 50;
/// Paczka starsza niż tyle to nowy początek liczenia, a nie spóźnienie.
const FAR: i64 = 500;

#[derive(PartialEq, Debug)]
pub enum Next {
    Packet(Vec<u8>),
    /// Zginęła. Następna, jeśli już jest, niesie zwykle jej słabszą kopię.
    Lost(Option<Vec<u8>>),
    /// Nie ma czego grać.
    Empty,
}

#[derive(Default)]
pub struct Jitter {
    held: BTreeMap<i64, Vec<u8>>,
    /// Numer ostatniej paczki; w sieci liczy się modulo 65536.
    last: Option<i64>,
    /// Którą paczkę zagrać teraz. Brak, gdy zbieramy zapas.
    due: Option<i64>,
}

impl Jitter {
    pub fn push(&mut self, number: u16, sound: Vec<u8>) {
        let number = self.last.map_or(i64::from(number), |last| last + i64::from(number.wrapping_sub(last as u16) as i16));
        if self.last.is_some_and(|last| (number - last).abs() > FAR) {
            self.held.clear();
            self.due = None;
        }
        self.last = Some(self.last.map_or(number, |last| if (number - last).abs() > FAR { number } else { last.max(number) }));
        if self.due.is_none_or(|due| number >= due) && !sound.is_empty() {
            self.held.insert(number, sound);
        }
    }

    /// `quiet`: teraz jest cisza, więc skrócenie zapasu nie zje słowa.
    pub fn next(&mut self, quiet: bool) -> Next {
        while self.held.len() > MOST || (quiet && self.held.len() > ENOUGH) {
            self.held.pop_first();
            self.due = self.held.first_key_value().map(|(number, _)| *number);
        }
        let due = match self.due {
            Some(due) => due,
            None if self.held.len() >= START => *self.held.first_key_value().unwrap().0,
            None => return Next::Empty,
        };
        if let Some(sound) = self.held.remove(&due) {
            self.due = Some(due + 1);
            return Next::Packet(sound);
        }
        if self.held.is_empty() {
            self.due = None; // zapas się skończył: zbieramy go od nowa
            return Next::Empty;
        }
        self.due = Some(due + 1);
        Next::Lost(self.held.get(&(due + 1)).cloned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(jitter: &mut Jitter, numbers: &[u16]) {
        numbers.iter().for_each(|&n| jitter.push(n, vec![n as u8]));
    }

    fn play(jitter: &mut Jitter) -> Vec<Next> {
        std::iter::from_fn(|| Some(jitter.next(false)).filter(|next| *next != Next::Empty)).collect()
    }

    fn packet(n: u16) -> Next {
        Next::Packet(vec![n as u8])
    }

    #[test]
    fn packets_wait_and_play_in_order_also_over_the_end_of_numbers() {
        let mut jitter = Jitter::default();
        fill(&mut jitter, &[65534, 0]);
        assert_eq!(jitter.next(false), Next::Empty, "za mały zapas");
        fill(&mut jitter, &[65535, 1]);
        assert_eq!(play(&mut jitter), [packet(65534), packet(65535), packet(0), packet(1)]);
        fill(&mut jitter, &[2, 3]);
        assert_eq!(jitter.next(false), Next::Empty, "po przerwie zapas zbiera się od nowa");
    }

    #[test]
    fn lost_packet_is_told_with_the_next_one() {
        let mut jitter = Jitter::default();
        fill(&mut jitter, &[10, 11, 13]);
        assert_eq!(play(&mut jitter), [packet(10), packet(11), Next::Lost(Some(vec![13])), packet(13)]);
        let mut jitter = Jitter::default();
        fill(&mut jitter, &[10, 13, 14]);
        assert_eq!(play(&mut jitter), [packet(10), Next::Lost(None), Next::Lost(Some(vec![13])), packet(13), packet(14)]);
    }

    #[test]
    fn late_packet_does_not_play_twice() {
        let mut jitter = Jitter::default();
        fill(&mut jitter, &[1, 2, 4, 5]);
        for _ in 0..3 {
            jitter.next(false);
        }
        fill(&mut jitter, &[3, 2]);
        assert_eq!(play(&mut jitter), [packet(4), packet(5)]);
    }

    #[test]
    fn too_much_in_store_is_cut_in_silence() {
        let mut jitter = Jitter::default();
        fill(&mut jitter, &(0..20).collect::<Vec<_>>());
        assert_eq!(jitter.next(false), packet(0));
        assert_eq!(jitter.next(true), packet(12));
        fill(&mut jitter, &(20..100).collect::<Vec<_>>());
        assert_eq!(jitter.next(false), packet(50), "zawsze najwyżej sekunda");
        fill(&mut jitter, &[5000, 5001, 5002]);
        assert_eq!(play(&mut jitter), [packet(5000), packet(5001), packet(5002)], "nowe liczenie");
    }
}
