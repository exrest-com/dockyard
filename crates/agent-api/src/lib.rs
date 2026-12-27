//! Wspólny kontrakt części agenta. Silnik (`desktop`) wykonuje narzędzia, `link` wystawia je
//! przez MCP, a `chat` prowadzi rozmowę z Claude. Spina je program główny.

pub mod winget;

use serde_json::Value;

/// Opis narzędzia widoczny dla modelu.
#[derive(Clone)]
pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    /// JSON Schema argumentów.
    pub schema: Value,
    /// Tylko czyta, niczego nie zmienia.
    pub read_only: bool,
}

/// Wynik wywołania narzędzia.
#[derive(Clone, Debug, Default)]
pub struct Output {
    pub text: String,
    pub image: Option<Image>,
    /// Model ma wiedzieć, że się nie udało.
    pub failed: bool,
}

#[derive(Clone, Debug)]
pub struct Image {
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

impl Output {
    pub fn text(text: impl Into<String>) -> Self {
        Output { text: text.into(), ..Default::default() }
    }

    pub fn error(text: impl Into<String>) -> Self {
        Output { text: text.into(), failed: true, ..Default::default() }
    }
}

/// Kontakt z człowiekiem w trakcie pracy narzędzia.
pub trait Host: Send + Sync {
    /// Krótki opis bieżącego kroku po polsku, np. „Klikam »Zapisz«”.
    fn step(&self, text: &str);
    /// Człowiek kazał przerwać. Sprawdzane przed każdym krokiem i w czasie czekania.
    fn stopped(&self) -> bool;
    /// Pyta o zgodę na krok trudny do cofnięcia i czeka na odpowiedź. `false` = nie rób tego.
    fn confirm(&self, question: &str) -> bool;
    /// Jak `confirm`, ale zdejmuje pytanie z ekranu, gdy `wanted` przestanie być prawdą.
    fn confirm_while(&self, question: &str, wanted: &dyn Fn() -> bool) -> bool {
        wanted() && self.confirm(question)
    }
    /// Jak `confirm_while`, ale pyta zawsze, także gdy człowiek wyłączył pytania. Kto nie umie tak zapytać, odmawia.
    fn insist_while(&self, _question: &str, _wanted: &dyn Fn() -> bool) -> bool {
        false
    }
    /// To samo bez warunku.
    fn insist(&self, question: &str) -> bool {
        self.insist_while(question, &|| true)
    }
    /// Zleca to nasz asystent, a nie inny program podłączony przez MCP. Kto tego nie wie, uchodzi za obcego.
    fn ours(&self) -> bool {
        false
    }
    /// Człowiek zwolnił nas z pytań o zwykłe rzeczy, które łatwo cofnąć. O poważne pytamy zawsze.
    fn trusts(&self) -> bool {
        false
    }
    /// Odpowiedź dla człowieka, którą model podał z góry razem z ostatnimi krokami. Wołane, gdy
    /// wszystkie się udały, zanim model zobaczy wynik: to oszczędza człowiekowi całą rundę czekania.
    fn say(&self, _text: &str) {}
    /// Miejsce na ekranie (lewo, góra, prawo, dół w pikselach), którego zaraz dotknie krok.
    fn touch(&self, _place: [i32; 4]) {}
    /// Zaczyna się albo kończy wywołanie narzędzia, które steruje komputerem.
    fn working(&self, _on: bool) {}
}

/// Zestaw narzędzi, który można wywołać z dowolnego wątku.
pub trait Toolbox: Send + Sync {
    fn tools(&self) -> Vec<Tool>;
    fn call(&self, name: &str, args: &Value, host: &dyn Host) -> Output;
}
