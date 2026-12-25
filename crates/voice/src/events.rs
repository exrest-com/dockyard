//! Zdarzenia oddajemy z osobnego wątku. Dzięki temu odbiorca może w nich wołać cokolwiek
//! (także zwolnić `Listener` albo `Speaker`) bez zakleszczenia i nie wstrzymuje dźwięku.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{channel, Sender},
        Arc,
    },
    thread,
};

pub(crate) struct Events<E> {
    tx: Sender<E>,
    alive: Arc<AtomicBool>,
}

impl<E> Clone for Events<E> {
    fn clone(&self) -> Self {
        Events { tx: self.tx.clone(), alive: self.alive.clone() }
    }
}

impl<E: Send + 'static> Events<E> {
    pub fn new(sink: Box<dyn Fn(E) + Send + Sync>) -> Self {
        let (tx, rx) = channel::<E>();
        let alive = Arc::new(AtomicBool::new(true));
        let open = alive.clone();
        thread::spawn(move || {
            for event in rx {
                if open.load(Ordering::SeqCst) {
                    sink(event);
                }
            }
        });
        Events { tx, alive }
    }

    pub fn send(&self, event: E) {
        let _ = self.tx.send(event);
    }

    /// Od tej chwili nic już nie dotrze do odbiorcy.
    pub fn close(&self) {
        self.alive.store(false, Ordering::SeqCst);
    }
}
