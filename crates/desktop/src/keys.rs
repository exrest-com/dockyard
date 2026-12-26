//! Zapis skrótów klawiszowych, np. `ctrl+shift+t`. Czyste funkcje.

use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Code(VIRTUAL_KEY),
    /// Znak zależny od układu klawiatury, np. `/`.
    Char(char),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chord {
    pub mods: Vec<VIRTUAL_KEY>,
    pub key: Key,
}

impl Chord {
    pub fn is(&self, key: VIRTUAL_KEY) -> bool {
        self.key == Key::Code(key)
    }

    pub fn has(&self, modifier: VIRTUAL_KEY) -> bool {
        self.mods.contains(&modifier)
    }

    /// Nazwa dla człowieka, np. „Ctrl+Shift+J”.
    pub fn name(&self) -> String {
        let mods = self.mods.iter().map(|m| key_name(*m));
        let key = match self.key {
            Key::Char(c) => c.to_uppercase().to_string(),
            Key::Code(code) => key_name(code),
        };
        mods.chain([key]).collect::<Vec<_>>().join("+")
    }

    /// Litera albo cyfra bez Ctrl i klawisza Windows; w menu i na wstążce wybiera polecenie.
    pub fn letter(&self) -> Option<char> {
        // Ctrl+Alt to prawy Alt, czyli zwykłe pisanie polskich liter.
        if (self.has(VK_CONTROL) && !self.has(VK_MENU)) || self.has(VK_LWIN) {
            return None;
        }
        match self.key {
            Key::Char(c) => Some(c),
            Key::Code(code) if matches!(code.0, 0x30..=0x5a) => Some((code.0 as u8 as char).to_ascii_lowercase()),
            Key::Code(_) => None,
        }
    }

    /// Alt trzymany jako skrót, a nie jako część prawego Alta.
    pub fn has_alt(&self) -> bool {
        self.has(VK_MENU) && !self.has(VK_CONTROL)
    }

    /// Wpisuje znak, zamiast wywoływać polecenie.
    pub fn writes(&self) -> bool {
        let shortcut = [VK_CONTROL, VK_MENU, VK_LWIN].iter().any(|m| self.has(*m));
        let printable = match self.key {
            Key::Char(_) => true,
            Key::Code(code) => matches!(code.0, 0x30..=0x5a) || code == VK_SPACE,
        };
        printable && !shortcut
    }
}

fn key_name(code: VIRTUAL_KEY) -> String {
    match code {
        VK_CONTROL => "Ctrl".into(),
        VK_MENU => "Alt".into(),
        VK_SHIFT => "Shift".into(),
        VK_LWIN => "Win".into(),
        VK_RETURN => "Enter".into(),
        VK_SPACE => words::pick("Spacja", "Space").into(),
        VK_DELETE => "Delete".into(),
        VK_INSERT => "Insert".into(),
        VIRTUAL_KEY(c @ 0x30..=0x5a) => (c as u8 as char).to_string(),
        VIRTUAL_KEY(c @ 0x70..=0x87) => format!("F{}", c - 0x6f),
        VIRTUAL_KEY(c) => words::say!("klawisz {c}", "key {c}"),
    }
}

pub fn is_modifier(code: VIRTUAL_KEY) -> bool {
    [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN].contains(&code)
}

/// Bez powtórzeń: podwojony modyfikator to ten sam skrót i ma podlegać tym samym zasadom.
pub fn unique<T: PartialEq>(all: Vec<T>) -> Vec<T> {
    all.into_iter().fold(Vec::new(), |mut out, one| {
        if !out.contains(&one) {
            out.push(one);
        }
        out
    })
}

/// Jeden skrót albo kilka po kolei, rozdzielonych spacją: `ctrl+a delete`.
pub fn parse(text: &str) -> Result<Vec<Chord>, String> {
    let chords: Vec<Chord> = text.split_whitespace().map(chord).collect::<Result<_, _>>()?;
    if chords.is_empty() {
        return Err("\"keys\" is empty; use e.g. \"enter\" or \"ctrl+s\"".into());
    }
    Ok(chords)
}

/// Klawisze trzymane razem, w dowolnej kolejności: `w+shift`.
pub fn together(text: &str) -> Result<Vec<Key>, String> {
    let lower = text.trim().to_lowercase();
    let names: Vec<&str> = lower.split(['+', ' ']).filter(|n| !n.is_empty()).collect();
    let keys = names.iter().map(|n| key_named(n).ok_or_else(|| format!("unknown key \"{n}\" in \"{text}\"")));
    let keys = unique(keys.collect::<Result<Vec<_>, _>>()?);
    if keys.is_empty() || keys.len() > 6 {
        return Err("\"keys\" must name 1 to 6 keys, e.g. \"w+shift\"".into());
    }
    // Trzymany klawisz Windows zamienia każdy następny w skrót systemowy.
    if keys.contains(&Key::Code(VK_LWIN)) {
        return Err("the Windows key cannot be held".into());
    }
    Ok(keys)
}

fn chord(text: &str) -> Result<Chord, String> {
    let lower = text.to_lowercase();
    // „ctrl++” to Ctrl i plus.
    let (mods, key) = match lower.strip_suffix("++") {
        Some(mods) => (mods, "+"),
        None if lower == "+" => ("", "+"),
        None => lower.rsplit_once('+').unwrap_or(("", &lower)),
    };
    let mods = mods.split('+').filter(|m| !m.is_empty());
    let mods = mods.map(|m| modifier(m).ok_or_else(|| format!("unknown modifier \"{m}\" in \"{text}\"")));
    let mods = unique(mods.collect::<Result<Vec<_>, _>>()?);
    let key = key_named(key).ok_or_else(|| {
        format!("unknown key \"{key}\" in \"{text}\"; to write text use {{\"do\":\"type\"}}")
    })?;
    // „alt+alt” to po prostu Alt.
    let mods = mods.into_iter().filter(|m| Key::Code(*m) != key).collect();
    let chord = Chord { mods, key };
    if chord.has(VK_CONTROL) && chord.has(VK_MENU) && chord.is(VK_DELETE) {
        return Err("Windows does not let programs press ctrl+alt+delete".into());
    }
    Ok(chord)
}

fn modifier(name: &str) -> Option<VIRTUAL_KEY> {
    Some(match name {
        "ctrl" | "control" => VK_CONTROL,
        "alt" => VK_MENU,
        "shift" => VK_SHIFT,
        "win" | "windows" | "meta" | "super" | "cmd" => VK_LWIN,
        _ => return None,
    })
}

fn key_named(name: &str) -> Option<Key> {
    let mut chars = name.chars();
    if let (Some(only), None) = (chars.next(), chars.next()) {
        // Windows szuka klawisza po 16 bitach, więc np. U+1000D byłby Enterem.
        if only.is_control() || only as u32 > 0xffff {
            return None;
        }
        let upper = only.to_ascii_uppercase();
        let code = upper.is_ascii_alphanumeric().then_some(Key::Code(VIRTUAL_KEY(upper as u16)));
        return Some(code.unwrap_or(Key::Char(only)));
    }
    if let Some(number) = name.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
        return (1..=24).contains(&number).then(|| Key::Code(VIRTUAL_KEY(VK_F1.0 + number - 1)));
    }
    let code = match name {
        "enter" | "return" => VK_RETURN,
        "esc" | "escape" => VK_ESCAPE,
        "tab" => VK_TAB,
        "space" => VK_SPACE,
        "backspace" => VK_BACK,
        "delete" | "del" => VK_DELETE,
        "insert" | "ins" => VK_INSERT,
        "home" => VK_HOME,
        "end" => VK_END,
        "pageup" | "pgup" => VK_PRIOR,
        "pagedown" | "pgdn" => VK_NEXT,
        "up" | "arrowup" => VK_UP,
        "down" | "arrowdown" => VK_DOWN,
        "left" | "arrowleft" => VK_LEFT,
        "right" | "arrowright" => VK_RIGHT,
        "menu" | "apps" => VK_APPS,
        "printscreen" => VK_SNAPSHOT,
        "plus" => return Some(Key::Char('+')),
        "minus" => return Some(Key::Char('-')),
        other => modifier(other)?,
    };
    Some(Key::Code(code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chords_and_sequences() {
        let one = parse("Ctrl+Shift+T").unwrap();
        assert_eq!(one, [Chord { mods: vec![VK_CONTROL, VK_SHIFT], key: Key::Code(VK_T) }]);
        assert_eq!(parse("ctrl+a delete").unwrap().len(), 2);
        assert_eq!(parse("ctrl++").unwrap()[0].key, Key::Char('+'));
        assert_eq!(parse("+").unwrap()[0].key, Key::Char('+'));
        assert!(parse("f12").unwrap()[0].is(VK_F12));
        assert!(parse("win").unwrap()[0].is(VK_LWIN));
        assert!(parse("alt+f4").unwrap()[0].has(VK_MENU));
    }

    #[test]
    fn doubled_modifiers_are_the_same_shortcut() {
        assert_eq!(parse("ctrl+ctrl+d").unwrap(), parse("ctrl+d").unwrap());
        assert_eq!(parse("alt+control+alt+ctrl+s").unwrap(), parse("alt+ctrl+s").unwrap());
        assert_eq!(together("ctrl+j+ctrl").unwrap(), together("ctrl+j").unwrap());
        assert_eq!((parse("alt+alt").unwrap(), parse("win+win").unwrap()), (parse("alt").unwrap(), parse("win").unwrap()));
    }

    #[test]
    fn names_for_questions() {
        let name = |text: &str| parse(text).unwrap()[0].name();
        assert_eq!((name("ctrl+shift+j"), name("alt+f4"), name("/")), ("Ctrl+Shift+J".into(), "Alt+F4".into(), "/".into()));
        let letter = |text: &str| parse(text).unwrap()[0].letter();
        assert_eq!((letter("alt+shift+t"), letter("ctrl+t"), letter("enter")), (Some('t'), None, None));
    }

    #[test]
    fn mistakes_are_explained() {
        assert!(parse("").is_err());
        assert!(parse("hello").unwrap_err().contains("type"));
        assert!(parse("hyper+a").unwrap_err().contains("hyper"));
        assert!(parse("ctrl+alt+delete").is_err());
        assert!(parse("f25").is_err());
    }

    #[test]
    fn enter_cannot_hide_in_a_character() {
        for hidden in ["\u{1000d}", "\u{1000a}", "\u{8}", "ctrl+\u{1b}", "ctrl+\u{1000d}"] {
            assert!(parse(hidden).is_err() && together(hidden).is_err(), "{hidden:?}");
        }
        assert!(parse("/").is_ok() && parse("ł").is_ok());
    }

    #[test]
    fn keys_held_together() {
        assert_eq!(together("W+Shift").unwrap(), [Key::Code(VK_W), Key::Code(VK_SHIFT)]);
        assert_eq!(together("up").unwrap(), [Key::Code(VK_UP)]);
        for bad in ["", "+", "w+hop", "win+d", "a+b+c+d+e+f+g"] {
            assert!(together(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn writing_keys() {
        assert!(parse("a").unwrap()[0].writes());
        assert!(parse("shift+a").unwrap()[0].writes());
        assert!(!parse("ctrl+a").unwrap()[0].writes());
        assert!(!parse("enter").unwrap()[0].writes());
    }
}
