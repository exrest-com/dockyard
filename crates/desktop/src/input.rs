//! Prawdziwa mysz i klawiatura (SendInput), używane dopiero, gdy element nie ma własnej akcji.

use crate::{
    keys::{is_modifier, unique, Chord, Key},
    link::{Done, Link},
    window,
};
use std::{
    cell::RefCell,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Mutex, Once,
    },
    thread,
    time::Duration,
};
use windows::Win32::{
    Foundation::{HWND, POINT},
    UI::{
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::{
            GetSystemMetrics, GetWindowLongPtrW, SetWindowLongPtrW, WindowFromPoint, GWL_EXSTYLE, SM_CXVIRTUALSCREEN,
            SM_CYVIRTUALSCREEN, SM_SWAPBUTTON, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WS_EX_LAYERED, WS_EX_TRANSPARENT,
        },
    },
};

const WHEEL_NOTCH: i32 = 120;
/// Gry sprawdzają klawisze i mysz co klatkę, więc krótszego naciśnięcia mogłyby nie zauważyć.
pub const TAP: Duration = Duration::from_millis(50);
/// Tyle dajemy grze, żeby zauważyła nowe położenie kursora.
const FRAME: Duration = Duration::from_millis(25);

/// Windows pozwala zmieniać okno pierwszoplanowe tylko procesowi, który ostatnio dostał wejście,
/// a puste zdarzenie myszy daje nam to prawo.
pub fn claim_foreground() {
    let _ = send(&[mouse(MOUSE_EVENT_FLAGS(0), 0, 0, 0)]);
}

fn send(events: &[INPUT]) -> Result<(), String> {
    // Testy działają na komputerze, przy którym ktoś pracuje, więc nie ruszają myszy ani klawiatury.
    #[cfg(test)]
    return tests::record(events);
    #[cfg(not(test))]
    really_send(events)
}

#[cfg(not(test))]
fn really_send(events: &[INPUT]) -> Result<(), String> {
    if events.iter().any(|e| e.r#type == INPUT_KEYBOARD || unsafe { e.Anonymous.mi.dwFlags } != MOUSE_EVENT_FLAGS(0)) {
        OURS.store(true, Ordering::Relaxed);
    }
    let sent = unsafe { SendInput(events, std::mem::size_of::<INPUT>() as i32) } as usize;
    if sent == events.len() { Ok(()) } else { Err("Windows blocked the simulated input".into()) }
}

fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: i32) -> INPUT {
    let mi = MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, ..Default::default() };
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }
}

/// Piksel ekranu → współrzędne 0–65535 całego pulpitu. Zaokrąglamy w górę, bo Windows przy
/// odwrotnym przeliczaniu obcina i trafiłby o piksel za blisko.
fn absolute(value: i32, start: i32, size: i32) -> i32 {
    let (offset, size) = (value as i64 - start as i64, size.max(1) as i64);
    ((offset * 65_536 + size - 1) / size).clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

fn move_event(x: i32, y: i32) -> INPUT {
    let metric = |index| unsafe { GetSystemMetrics(index) };
    let dx = absolute(x, metric(SM_XVIRTUALSCREEN), metric(SM_CXVIRTUALSCREEN));
    let dy = absolute(y, metric(SM_YVIRTUALSCREEN), metric(SM_CYVIRTUALSCREEN));
    mouse(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK, dx, dy, 0)
}

pub fn move_to(x: i32, y: i32) -> Result<(), String> {
    send(&[move_event(x, y)])
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Button {
    Left,
    Right,
}

fn button_events(button: Button) -> [INPUT; 2] {
    // Przy zamienionych przyciskach „lewy” sprzętowy działa jak prawy.
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let (down, up) = if (button == Button::Left) != swapped {
        (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
    } else {
        (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
    };
    [mouse(down, 0, 0, 0), mouse(up, 0, 0, 0)]
}

/// Wciśnięte klawisze albo przycisk myszy. Puszcza je `Drop`, więc nie zostaną wciśnięte także po
/// błędzie i po „Stop”.
pub struct Held(Vec<INPUT>);

/// To samo dla paniki: w wydaniu kończy ona program bez wołania `Drop`.
static HELD: Mutex<Vec<INPUT>> = Mutex::new(Vec::new());

impl Held {
    fn new(down: &[INPUT], up: Vec<INPUT>) -> Result<Self, String> {
        static HOOK: Once = Once::new();
        HOOK.call_once(|| {
            let earlier = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                // Panika mogła wypaść z zamkniętym zamkiem, więc na niego nie czekamy.
                if let Ok(held) = HELD.try_lock() {
                    if !held.is_empty() {
                        let _ = send(&held);
                    }
                }
                earlier(info);
            }));
        });
        *HELD.lock().unwrap_or_else(|e| e.into_inner()) = up.clone();
        let held = Held(up);
        send(down)?;
        Ok(held)
    }

    pub fn button(button: Button) -> Result<Self, String> {
        let [down, up] = button_events(button);
        Held::new(&[down], vec![up])
    }

    /// `scan` = kody klawiszy zamiast znaczeń, tak jak widzą je gry.
    pub fn keys(keys: &[Key], scan: bool) -> Result<Self, String> {
        let (mods, keys) = held_codes(keys)?;
        let codes = [mods, keys].concat();
        let event = |code: VIRTUAL_KEY, up| if scan { scan_key(code, up) } else { key(code, up) };
        let down: Vec<INPUT> = codes.iter().map(|c| event(*c, false)).collect();
        Held::new(&down, codes.iter().rev().map(|c| event(*c, true)).collect())
    }
}

/// Modyfikatory i pozostałe klawisze trzymane razem. Modyfikatory idą pierwsze i puszczamy je ostatnie, bo
/// tak oceniliśmy skrót: w `enter+shift` sam Enter zdążyłby wysłać wiadomość.
pub fn held_codes(keys: &[Key]) -> Result<(Vec<VIRTUAL_KEY>, Vec<VIRTUAL_KEY>), String> {
    let (mut mods, mut rest) = (Vec::new(), Vec::new());
    for key in keys {
        let (extra, code) = codes_of(&Chord { mods: Vec::new(), key: *key })?;
        mods.extend(extra);
        if is_modifier(code) { mods.push(code) } else { rest.push(code) }
    }
    Ok((unique(mods), unique(rest)))
}

impl Drop for Held {
    fn drop(&mut self) {
        // Windows może na moment odmówić, np. gdy pojawi się pytanie UAC.
        for _ in 0..4 {
            if send(&self.0).is_ok() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        HELD.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

pub fn click(x: i32, y: i32, button: Button, count: usize) -> Result<(), String> {
    // Ruch i przyciski w jednym pakiecie, żeby ręka użytkownika nie wcisnęła się pomiędzy.
    let mut events = vec![move_event(x, y)];
    (0..count).for_each(|_| events.extend(button_events(button)));
    send(&events)
}

/// Przytrzymuje przycisk myszy w punkcie. Tak też klika się w grach, które sprawdzają mysz co klatkę.
pub fn hold_button(x: i32, y: i32, button: Button, time: Duration, veil: &mut Veil, link: &Link) -> Done<()> {
    move_to(x, y)?;
    link.sleep(FRAME)?;
    let held = Held::button(button)?;
    if veil.is_up() && time > 2 * FRAME {
        // Przy długim trzymaniu „Stop” w oknie Dockyard musi dać się kliknąć, więc zasłona wraca dopiero na koniec.
        link.sleep(FRAME)?;
        veil.lower();
        link.sleep(time - FRAME)?;
        veil.lift(x, y);
    } else {
        link.sleep(time)?;
    }
    drop(held);
    Ok(())
}

/// Przeciąga małymi krokami, bo programy zaczynają przeciąganie dopiero po ruchu, a gry widzą mysz co klatkę.
pub fn drag(from: (i32, i32), to: (i32, i32), button: Button, link: &Link) -> Done<()> {
    const STEPS: i32 = 14;
    move_to(from.0, from.1)?;
    link.sleep(FRAME)?;
    let held = Held::button(button)?;
    for i in 1..=STEPS {
        link.sleep(Duration::from_millis(14))?;
        let along = |a: i32, b: i32| a + (b - a) * i / STEPS;
        move_to(along(from.0, to.0), along(from.1, to.1))?;
    }
    link.sleep(Duration::from_millis(60))?;
    drop(held);
    Ok(())
}

/// Obraca kółkiem nad punktem; dodatnie = w dół.
pub fn wheel(x: i32, y: i32, notches: i32) -> Result<(), String> {
    move_to(x, y)?;
    send(&[mouse(MOUSEEVENTF_WHEEL, 0, 0, -notches * WHEEL_NOTCH)])
}

fn is_extended(code: VIRTUAL_KEY) -> bool {
    matches!(
        code,
        VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_INSERT | VK_DELETE | VK_LWIN
            | VK_APPS | VK_SNAPSHOT
    )
}

fn key_event(code: VIRTUAL_KEY, up: bool, meaning: VIRTUAL_KEY, extra: KEYBD_EVENT_FLAGS) -> INPUT {
    let mut flags = extra;
    if is_extended(code) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    let scan = unsafe { MapVirtualKeyW(code.0 as u32, MAPVK_VK_TO_VSC) } as u16;
    let ki = KEYBDINPUT { wVk: meaning, wScan: scan, dwFlags: flags, ..Default::default() };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
}

fn key(code: VIRTUAL_KEY, up: bool) -> INPUT {
    key_event(code, up, code, KEYBD_EVENT_FLAGS(0))
}

/// Klawisz podany samym kodem skanowania; tylko takie widzi DirectInput.
fn scan_key(code: VIRTUAL_KEY, up: bool) -> INPUT {
    key_event(code, up, VIRTUAL_KEY(0), KEYEVENTF_SCANCODE)
}

/// Skrót z klawiszem, który naprawdę zostanie wciśnięty na tym układzie klawiatury.
pub fn resolve(chord: &Chord) -> Result<Chord, String> {
    let c = match chord.key {
        Key::Code(_) => return Ok(chord.clone()),
        Key::Char(c) => c,
    };
    let missing = || format!("the keyboard layout has no key for \"{c}\"");
    // Windows przyjmuje 16 bitów, więc dalszy znak zostałby obcięty do innego, np. do Entera.
    let unit = u16::try_from(c as u32).ok().filter(|_| !c.is_control()).ok_or_else(missing)?;
    let found = unsafe { VkKeyScanW(unit) };
    if found == -1 {
        return Err(missing());
    }
    let mut mods = chord.mods.clone();
    // Starszy bajt mówi, co trzeba trzymać, żeby na tym układzie powstał ten znak.
    let extra = [(1, VK_SHIFT), (2, VK_CONTROL), (4, VK_MENU)];
    mods.extend(extra.iter().filter(|(bit, m)| (found >> 8) & bit != 0 && !chord.has(*m)).map(|(_, m)| *m));
    Ok(Chord { mods, key: Key::Code(VIRTUAL_KEY((found & 0xff) as u16)) })
}

/// Klawisze do wciśnięcia razem: modyfikatory i klawisz właściwy.
fn codes_of(chord: &Chord) -> Result<(Vec<VIRTUAL_KEY>, VIRTUAL_KEY), String> {
    let real = resolve(chord)?;
    match real.key {
        Key::Code(code) => Ok((real.mods, code)),
        Key::Char(c) => Err(format!("\"{c}\" is not a key")),
    }
}

pub fn press(chord: &Chord) -> Result<(), String> {
    let (mods, code) = codes_of(chord)?;
    let down = mods.iter().map(|m| key(*m, false)).chain([key(code, false), key(code, true)]);
    let events: Vec<INPUT> = down.chain(mods.iter().rev().map(|m| key(*m, true))).collect();
    send(&events)
}

/// Naciśnięcie dla gier: na tyle długie, żeby zobaczyła je co najmniej jedna klatka.
pub fn tap(chord: &Chord, link: &Link) -> Done<()> {
    let (mods, code) = codes_of(chord)?;
    let keys: Vec<Key> = mods.into_iter().chain([code]).map(Key::Code).collect();
    let held = Held::keys(&keys, true)?;
    link.sleep(TAP)?;
    drop(held);
    Ok(())
}

/// Wpisuje kawałek tekstu znak po znaku, niezależnie od układu klawiatury.
pub fn write(text: &str) -> Result<(), String> {
    let mut events = Vec::new();
    for c in text.chars() {
        match c {
            '\n' => events.extend([key(VK_RETURN, false), key(VK_RETURN, true)]),
            '\t' => events.extend([key(VK_TAB, false), key(VK_TAB, true)]),
            c => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    for flags in [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP] {
                        let ki = KEYBDINPUT { wScan: *unit, dwFlags: flags, ..Default::default() };
                        events.push(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } });
                    }
                }
            }
        }
    }
    send(&events)
}

thread_local! {
    /// Nasze okna przepuszczające teraz mysz i style, które im dołożyliśmy.
    static LIFTED: RefCell<Vec<(HWND, isize)>> = const { RefCell::new(Vec::new()) };
}

/// Nasze okna (rozmowa, pasek) leżą na wierzchu i mogą zasłaniać cel. Na czas kliknięcia przepuszczają
/// mysz; `Drop` zdejmuje dołożone style, także po błędzie.
#[derive(Default)]
pub struct Veil(());

impl Veil {
    /// Odsłania punkt spod naszych okien. Cel zawsze należy do innego programu.
    pub fn lift(&mut self, x: i32, y: i32) {
        for _ in 0..6 {
            let top = window::root(unsafe { WindowFromPoint(POINT { x, y }) });
            if !window::is_own(top) || LIFTED.with_borrow(|all| all.iter().any(|(h, _)| *h == top)) {
                return;
            }
            unsafe {
                let style = GetWindowLongPtrW(top, GWL_EXSTYLE);
                let added = (WS_EX_LAYERED | WS_EX_TRANSPARENT).0 as isize & !style;
                LIFTED.with_borrow_mut(|all| all.push((top, added)));
                SetWindowLongPtrW(top, GWL_EXSTYLE, style | added);
            }
        }
    }

    pub fn is_up(&self) -> bool {
        LIFTED.with_borrow(|all| !all.is_empty())
    }

    pub fn lower(&mut self) {
        lower_veils();
    }
}

impl Drop for Veil {
    fn drop(&mut self) {
        lower_veils();
    }
}

/// Nasze okna znów łapią mysz. Potrzebne też na czas pytania, bo kliknięcie człowieka w „Tak”
/// trafiłoby w program pod spodem.
pub fn lower_veils() {
    for (hwnd, added) in LIFTED.take() {
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style & !added);
        }
    }
}

/// Od ostatniego sprawdzenia sami wysłaliśmy wejście.
static OURS: AtomicBool = AtomicBool::new(false);
static HUMAN: AtomicU32 = AtomicU32::new(0);

/// Licznik, który rośnie, gdy człowiek kliknie albo naciśnie Enter lub klawisz Windows. Dzięki niemu
/// okna otwartego przez człowieka nie bierzemy za skutek naszego kroku.
pub fn human_presses() -> u32 {
    let keys = [VK_LBUTTON, VK_RETURN, VK_LWIN, VK_RWIN];
    // Najniższy bit: klawisz był wciśnięty od poprzedniego sprawdzenia.
    let pressed = keys.iter().filter(|k| unsafe { GetAsyncKeyState(k.0 as i32) } & 1 != 0).count() > 0;
    let ours = OURS.swap(false, Ordering::Relaxed);
    if pressed && !ours {
        HUMAN.fetch_add(1, Ordering::Relaxed);
    }
    HUMAN.load(Ordering::Relaxed)
}

/// Pomija kliknięcia z czasu, gdy człowiek odpowiadał na nasze pytanie.
pub fn forget_presses_since(count: u32) {
    human_presses();
    HUMAN.store(count, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// Zdarzenia, które poszłyby do Windows; `None` = wejście w testach wyłączone.
        static LOG: RefCell<Option<Vec<INPUT>>> = const { RefCell::new(None) };
    }

    pub fn record(events: &[INPUT]) -> Result<(), String> {
        LOG.with_borrow_mut(|log| match log {
            Some(log) => {
                log.extend_from_slice(events);
                Ok(())
            }
            None => Err("input is off in tests".into()),
        })
    }

    /// (kod skanowania, znaczenie, czy puszczony) wszystkich klawiszy wysłanych przez `work`.
    fn keys_sent(work: impl FnOnce()) -> Vec<(u16, u16, bool)> {
        // Trzymane klawisze pamięta cały proces, więc testy nie mogą trzymać ich naraz.
        static TURN: Mutex<()> = Mutex::new(());
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        LOG.set(Some(Vec::new()));
        work();
        let log = LOG.take().unwrap();
        let read = |e: &INPUT| unsafe { e.Anonymous.ki };
        log.iter().map(read).map(|k| (k.wScan, k.wVk.0, k.dwFlags.contains(KEYEVENTF_KEYUP))).collect()
    }

    #[test]
    fn games_get_scan_codes_and_programs_get_meanings() {
        let game = keys_sent(|| drop(Held::keys(&[Key::Code(VK_UP), Key::Code(VK_SHIFT)], true)));
        // Modyfikator zawsze pierwszy, a puszczony ostatni, bez względu na kolejność w prośbie.
        assert_eq!(game, [(0x2a, 0, false), (0x48, 0, false), (0x48, 0, true), (0x2a, 0, true)]);
        let program = keys_sent(|| press(&Chord { mods: vec![VK_SHIFT], key: Key::Code(VK_UP) }).unwrap());
        let (shift, up) = ((0x2a, VK_SHIFT.0), (0x48, VK_UP.0));
        assert_eq!(program, [(shift.0, shift.1, false), (up.0, up.1, false), (up.0, up.1, true), (shift.0, shift.1, true)]);
    }

    #[test]
    fn modifiers_go_down_first_and_up_last() {
        use crate::keys::together;
        for (held, order) in [
            ("enter+shift", vec![VK_SHIFT, VK_RETURN]),
            ("u+ctrl", vec![VK_CONTROL, VK_U]),
            ("d+alt+shift+a", vec![VK_MENU, VK_SHIFT, VK_D, VK_A]),
        ] {
            let sent = keys_sent(|| drop(Held::keys(&together(held).unwrap(), false).unwrap()));
            let part = |up| sent.iter().filter(|k| k.2 == up).map(|k| VIRTUAL_KEY(k.1)).collect::<Vec<_>>();
            assert_eq!((part(false), part(true)), (order.clone(), order.into_iter().rev().collect()), "{held}");
        }
    }

    #[test]
    fn only_the_real_key_counts() {
        let char = |c| Chord { mods: Vec::new(), key: Key::Char(c) };
        for hidden in ['\u{1000d}', '\r', '\u{8}', '\u{1f600}'] {
            assert!(resolve(&char(hidden)).is_err(), "{hidden:?}");
        }
        // Zwykły znak dostaje klawisz i to on podlega ocenie.
        assert!(matches!(resolve(&char('/')).unwrap().key, Key::Code(code) if code != VK_RETURN));
    }

    #[test]
    fn held_keys_are_released_after_an_error_and_a_panic() {
        let failing = || -> Result<(), String> {
            let _held = Held::keys(&[Key::Code(VK_SPACE)], true)?;
            Err("coś poszło nie tak".into())
        };
        assert_eq!(keys_sent(|| assert!(failing().is_err())), [(0x39, 0, false), (0x39, 0, true)]);
        let panicking = || {
            let _held = Held::keys(&[Key::Code(VK_SPACE)], true).unwrap();
            panic!("panika w trakcie trzymania");
        };
        let sent = keys_sent(|| assert!(std::panic::catch_unwind(panicking).is_err()));
        // Raz puszcza hak, który działa także w wydaniu, a raz `Drop`.
        assert_eq!(sent, [(0x39, 0, false), (0x39, 0, true), (0x39, 0, true)]);
        assert!(HELD.lock().unwrap().is_empty());
    }

    /// Tak Windows przelicza z powrotem na piksele.
    fn back(value: i32, start: i32, size: i32) -> i32 {
        ((value as i64 * size as i64) / 65_536) as i32 + start
    }

    #[test]
    fn absolute_hits_the_exact_pixel_on_every_layout() {
        // zwykły ekran; monitor po lewej od głównego; trzy monitory; ekran 4K nad głównym
        for (start, size) in [(0, 1920), (-2560, 4480), (-1080, 6920), (-2160, 3240)] {
            for value in [start, start + 1, -1, 0, 777, start + size / 2, start + size - 1] {
                if value >= start && value < start + size {
                    assert_eq!(back(absolute(value, start, size), start, size), value, "{value} w {start}+{size}");
                }
            }
        }
    }
}
