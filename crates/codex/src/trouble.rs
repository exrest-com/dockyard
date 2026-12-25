//! Kłopoty po ludzku. Codex zgłasza je raz kategorią, raz samym tekstem, więc rozpoznajemy oba.

use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MISSING: &str =
    "Nie znalazłem programu Codex. Zainstaluj aplikację Codex od OpenAI i zaloguj się w niej kontem ChatGPT.";
pub const SIGN_IN: &str = "Codex nie jest zalogowany. Zaloguj się w aplikacji Codex kontem ChatGPT.";
pub const OUTDATED: &str = "Ta wersja Codexa nie obsługuje rozmowy głosowej. Zaktualizuj aplikację Codex.";
pub const OFFLINE: &str = "Nie ma połączenia z OpenAI. Sprawdź internet.";
pub const NO_TOOLS: &str =
    "Narzędzia Dockyard nie odpowiadają, więc asystent nie może sterować komputerem. Spróbuj jeszcze raz.";
pub const LOST: &str = "Codex niespodziewanie zakończył pracę. Zacznij rozmowę jeszcze raz.";
pub const BROKEN: &str = "Rozmowa z OpenAI została przerwana. Zacznij ją jeszcze raz.";
pub const NO_TALK: &str = "Nie trwa żadna rozmowa.";
const BUSY: &str = "OpenAI jest teraz przeciążone. Spróbuj ponownie za chwilę.";
const NO_ACCESS: &str = "To konto ChatGPT nie ma dostępu do rozmowy głosowej w Codexie.";
const BAD_OFFER: &str = "Nie udało się zestawić dźwięku rozmowy. Spróbuj jeszcze raz.";

pub fn foreign(what: &str) -> String {
    format!("Codex ma włączone obce narzędzie ({what}), więc dla bezpieczeństwa nie zaczynam rozmowy.")
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trouble {
    pub message: String,
    pub login: bool,
    /// Rozmowa nie ma dalej sensu. Bez tego nie udało się tylko jedno zadanie.
    pub fatal: bool,
}

impl Trouble {
    pub fn new(message: impl Into<String>) -> Self {
        Trouble { message: message.into(), login: false, fatal: true }
    }

    pub fn sign_in() -> Self {
        Trouble { login: true, ..Self::new(SIGN_IN) }
    }

    fn passing(message: impl Into<String>) -> Self {
        Trouble { fatal: false, ..Self::new(message) }
    }
}

/// `kind` to kategoria (`codexErrorInfo`, bywa pusta), `reason` to oryginalna treść, a `resets`
/// to znany z wcześniejszych zdarzeń czas odnowienia limitu.
pub fn explain(kind: &Value, reason: &str, resets: Option<u64>) -> Trouble {
    // Kategoria z dodatkami przychodzi jako obiekt z jednym polem.
    let name = kind.as_str().or_else(|| kind.as_object()?.keys().next().map(String::as_str)).unwrap_or_default();
    let reason = inner(reason);
    let low = reason.to_lowercase();
    let says = |signs: &[&str]| signs.iter().any(|sign| low.contains(sign));

    if matches!(name, "usageLimitExceeded" | "sessionBudgetExceeded")
        || says(&["usage limit", "usage_limit", "insufficient_quota", "out of credits", "spend cap"])
    {
        return Trouble::new(limit(resets));
    }
    if name == "unauthorized"
        || says(&["status 401", "unauthorized", "authentication required", "refresh token", "token_expired", "sign in again"])
    {
        return Trouble::sign_in();
    }
    if says(&["status 403", "forbidden"]) {
        return Trouble::new(NO_ACCESS);
    }
    if says(&["unknown variant", "experimentalapi", "unknown field", "missing field", "unexpected argument"]) {
        return Trouble::new(OUTDATED);
    }
    if says(&["invalid_offer", "failed to parse offer"]) {
        return Trouble::new(BAD_OFFER);
    }
    if matches!(name, "serverOverloaded" | "rateLimitExceeded" | "internalServerError")
        || says(&["status 429", "status 500", "status 502", "status 503", "overloaded"])
    {
        return Trouble::passing(BUSY);
    }
    if matches!(name, "httpConnectionFailed" | "responseStreamConnectionFailed" | "responseStreamDisconnected")
        || name == "responseTooManyFailedAttempts"
        || says(&["connection failed", "error sending request", "timed out", "dns error", "routing discovery failed"])
    {
        return Trouble::passing(OFFLINE);
    }
    match reason.trim() {
        "" => Trouble::passing("Codex nie dokończył zadania. Spróbuj ponownie."),
        reason => Trouble::passing(format!("Codex zgłosił błąd: {}", reason.chars().take(200).collect::<String>())),
    }
}

/// Treść błędu serwera bywa opakowana w JSON.
fn inner(reason: &str) -> String {
    let Ok(body) = serde_json::from_str::<Value>(reason) else { return reason.to_owned() };
    let error = &body["error"];
    let parts = [&error["code"], &error["message"]].map(|part| part.as_str().unwrap_or_default());
    parts.join(" ").trim().to_owned()
}

/// Kiedy odnowi się limit, jeśli to zdarzenie `account/rateLimits/updated` mówi, że się skończył.
pub fn exhausted(limits: &Value) -> Option<Option<u64>> {
    let main = limits["limitId"].is_null() || limits["limitId"] == "codex";
    // Kto ma dokupione środki, może pracować dalej.
    let credits = &limits["credits"];
    let paid = credits["hasCredits"] == true || credits["unlimited"] == true;
    (main && !paid && limits["rateLimitReachedType"].is_string()).then(|| resets(limits))
}

/// Czas odnowienia zużytego okna; gdy zużyte są oba, liczy się późniejsze.
pub fn resets(limits: &Value) -> Option<u64> {
    let windows = [&limits["primary"], &limits["secondary"]];
    windows.iter().filter(|w| w["usedPercent"].as_f64() >= Some(100.0)).filter_map(|w| w["resetsAt"].as_u64()).max()
}

pub fn limit(resets: Option<u64>) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |now| now.as_secs());
    match resets.and_then(|at| at.checked_sub(now)).filter(|left| *left > 0) {
        Some(left) => format!("Limit konta ChatGPT się skończył. Odnowi się {}.", after(left)),
        None => "Limit konta ChatGPT się skończył. Spróbuj później.".into(),
    }
}

fn after(seconds: u64) -> String {
    let minutes = seconds.div_ceil(60);
    match (minutes / (24 * 60), minutes / 60) {
        (1, _) => "za mniej więcej dzień".into(),
        (days @ 2.., _) => format!("za {days} dni"),
        (0, 0) => format!("za {minutes} min"),
        (0, hours) if minutes.is_multiple_of(60) => format!("za {hours} godz."),
        (0, hours) => format!("za {hours} godz. i {} min", minutes % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Treści zebrane z prawdziwego Codexa: bez konta, bez sieci i ze złą ofertą.
    #[test]
    fn names_the_reason() {
        let said = |kind: Value, reason: &str| explain(&kind, reason, None);
        let no_key = "unexpected status 401 Unauthorized: You didn't provide an API key. You need to provide your API key";
        assert_eq!(said(Value::Null, no_key), Trouble::sign_in());
        assert_eq!(said(json!("unauthorized"), ""), Trouble::sign_in());
        assert_eq!(said(Value::Null, "Connection failed: error sending request").message, OFFLINE);
        assert_eq!(said(json!({ "responseStreamDisconnected": { "httpStatusCode": null } }), "x").message, OFFLINE);
        assert_eq!(said(Value::Null, "Invalid request: unknown variant `thread/realtime/start`, expected").message, OUTDATED);
        assert_eq!(said(Value::Null, "error: unexpected argument '--x' found").message, OUTDATED);
        let offer = "{\n \"error\": { \"message\": \"Failed to parse offer: syntax error\", \"code\": \"invalid_offer\" } }";
        assert_eq!(said(Value::Null, offer).message, BAD_OFFER);
        assert!(!said(json!("serverOverloaded"), "").fatal);
        assert!(said(json!("other"), "Coś nowego").message.ends_with("Coś nowego"));
    }

    #[test]
    fn says_when_the_limit_comes_back() {
        assert!(explain(&json!("usageLimitExceeded"), "", None).message.contains("Spróbuj później"));
        assert!(explain(&Value::Null, "You’ve hit your usage limit.", None).fatal);
        for (seconds, said) in [
            (30, "za 1 min"),
            (45 * 60, "za 45 min"),
            (2 * 3600, "za 2 godz."),
            (2 * 3600 + 900, "za 2 godz. i 15 min"),
            (30 * 3600, "za mniej więcej dzień"),
            (75 * 3600, "za 3 dni"),
        ] {
            assert_eq!(after(seconds), said);
        }
    }

    #[test]
    fn limit_event_counts_only_when_nothing_is_left() {
        let limits = |reached: Value, credits: bool| {
            json!({
                "limitId": "codex",
                "primary": { "usedPercent": 100, "resetsAt": 50 },
                "secondary": { "usedPercent": 20, "resetsAt": 90 },
                "credits": { "hasCredits": credits, "unlimited": false },
                "rateLimitReachedType": reached,
            })
        };
        assert_eq!(exhausted(&limits(json!("rate_limit_reached"), false)), Some(Some(50)));
        assert_eq!(exhausted(&limits(json!("rate_limit_reached"), true)), None);
        assert_eq!(exhausted(&limits(Value::Null, false)), None);
        let mut other = limits(json!("rate_limit_reached"), false);
        other["limitId"] = json!("inny_model");
        assert_eq!(exhausted(&other), None);
    }
}
