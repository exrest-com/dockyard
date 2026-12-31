//! Zdarzenia programu. Tauri, gdy dwa wątki ogłaszają coś w tej samej chwili, potrafi odłożyć jedno z nich do następnego ogłoszenia,
//! a okna pokazywałyby wtedy stary stan. Dlatego ogłasza jeden wątek, po kolei.

use serde::Serialize;
use std::{
    sync::{
        mpsc::{channel, Sender},
        LazyLock, Mutex,
    },
    thread,
};
use tauri::{AppHandle, Emitter as _, Result};

static LINE: LazyLock<Mutex<Sender<(AppHandle, &'static str, String)>>> = LazyLock::new(|| {
    let (line, inbox) = channel::<(AppHandle, &'static str, String)>();
    thread::spawn(move || inbox.into_iter().for_each(|(app, event, news)| drop(app.emit_str(event, news))));
    Mutex::new(line)
});

pub trait Emitter {
    fn emit(&self, event: &'static str, news: impl Serialize) -> Result<()>;
}

impl Emitter for AppHandle {
    fn emit(&self, event: &'static str, news: impl Serialize) -> Result<()> {
        let news = serde_json::to_string(&news)?;
        let _ = LINE.lock().unwrap().send((self.clone(), event, news));
        Ok(())
    }
}
