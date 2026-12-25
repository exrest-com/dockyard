//! Strona programu: pyta usługę i podtrzymuje jej pracę.

use crate::{server::PIPE, Ask, Rule, State, VERSION};
use pipe::Pipe;
use std::{
    io::{self, ErrorKind},
    time::{Duration, Instant},
};

const PATIENCE: Duration = Duration::from_secs(4);
const LONGEST: usize = 256 * 1024;

/// Czemu nie ma rozmowy.
#[derive(Debug)]
pub enum Lost {
    /// Usługa jest z innej wersji programu.
    Outdated,
    Broken(io::Error),
}

impl From<io::Error> for Lost {
    fn from(error: io::Error) -> Self {
        Self::Broken(error)
    }
}

pub struct Client {
    pipe: Pipe,
    waiting: Vec<u8>,
}

impl Client {
    pub fn connect() -> io::Result<Self> {
        pipe::connect_system(PIPE).map(Self::over)
    }

    pub(crate) fn over(pipe: Pipe) -> Self {
        Self { pipe, waiting: Vec::new() }
    }

    #[cfg(test)]
    pub(crate) fn pipe(&self) -> &Pipe {
        &self.pipe
    }

    /// Podaje usłudze krzywe i dostaje to, co teraz robi.
    pub fn ask(&mut self, rules: &[Rule]) -> Result<State, Lost> {
        let mut line = serde_json::to_vec(&Ask { rules: rules.to_vec() }).map_err(io::Error::from)?;
        line.push(b'\n');
        self.pipe.write_within(&line, PATIENCE)?;
        let start = Instant::now();
        let end = loop {
            if let Some(end) = self.waiting.iter().position(|byte| *byte == b'\n') {
                break end;
            }
            let mut buffer = [0; 4096];
            let count = self.pipe.read_within(&mut buffer, None, PATIENCE.saturating_sub(start.elapsed()))?;
            if count == 0 || self.waiting.len() > LONGEST {
                return Err(io::Error::from(ErrorKind::UnexpectedEof).into());
            }
            self.waiting.extend_from_slice(&buffer[..count]);
        };
        let line: Vec<u8> = self.waiting.drain(..=end).collect();
        // Najpierw sam numer: reszta odpowiedzi z innej wersji może wyglądać inaczej.
        let answer: serde_json::Value = serde_json::from_slice(&line).map_err(io::Error::from)?;
        if answer["version"] != VERSION {
            return Err(Lost::Outdated);
        }
        Ok(serde_json::from_value(answer).map_err(io::Error::from)?)
    }
}
