//! Rozmowa na żywo: mikrofon i głos asystenta płyną wprost między tym programem a OpenAI (WebRTC).
//! Kiedy rozmawiać, mówi `src/live.rs`. Dźwięku nigdzie nie zapisujemy.
//!
//! Są tu dwa wątki i oba giną razem z rozmową: jeden od dźwięku ([`talk`]), drugi od sieci ([`link`]).

mod flow;
mod gain;
mod jitter;
pub mod link;
pub mod sound;
mod talk;

use sound::Devices;
use std::{
    sync::mpsc::{channel, Sender},
    thread,
};
use talk::Order;

#[derive(Clone, PartialEq, Debug)]
pub enum Event {
    /// Oferta, którą trzeba zanieść do OpenAI.
    Offer(String),
    /// Połączono.
    Ready,
    /// Kogo teraz słychać.
    Sound { speaking: bool, hearing: bool },
    /// Głośność do pokazania, 0–1.
    Level(f32),
    /// Koniec z powodu kłopotu; tekst jest dla człowieka.
    Failed(String),
}

/// Trwająca rozmowa. Upuszczona kończy się i zwalnia mikrofon.
pub struct Call(Sender<Order>);

impl Call {
    /// Bierze mikrofon (wyciszony) i głośnik i składa ofertę. Wieści przychodzą z wątku rozmowy.
    pub fn open(tell: impl Fn(Event) + Send + 'static) -> Self {
        Self::with(|| Ok(Box::new(sound::Usual::new()?) as Box<dyn Devices>), tell)
    }

    /// To samo na cudzych urządzeniach.
    pub fn with(devices: impl FnOnce() -> Result<Box<dyn Devices>, String> + Send + 'static, tell: impl Fn(Event) + Send + 'static) -> Self {
        let (orders, inner) = channel();
        let own = orders.clone();
        let _ = thread::Builder::new().name("rozmowa".into()).spawn(move || talk::run(Box::new(devices), inner, own, &tell));
        Call(orders)
    }

    pub fn answer(&self, sdp: String) {
        let _ = self.0.send(Order::Answer(sdp));
    }

    /// Czy OpenAI ma słyszeć mikrofon.
    pub fn mic(&self, on: bool) {
        let _ = self.0.send(Order::Mic(on));
    }

    /// Ucisza asystenta do następnej odpowiedzi albo to cofa.
    pub fn hush(&self, on: bool) {
        let _ = self.0.send(Order::Hush(on));
    }
}

/// Sieć też trzyma koniec tej kolejki, więc samo zniknięcie naszego niczego by nie skończyło.
impl Drop for Call {
    fn drop(&mut self) {
        let _ = self.0.send(Order::End);
    }
}
