//! Pytanie, czy da się rozmawiać: konto i głosy. Danych logowania nie dotykamy, zna je tylko Codex.

use crate::{
    process::Process,
    protocol::{self, text, Message},
    settings, trouble,
};
use serde_json::{json, Value};
use std::{env, sync::mpsc::channel, thread, time::{Duration, Instant}};

/// Konto sprawdza serwer OpenAI, zwykle w sekundę.
const LIMIT: Duration = Duration::from_secs(12);

#[derive(Clone, Debug, PartialEq)]
pub struct Account {
    /// Zalogowane konto ChatGPT; klucz API nie wystarcza.
    pub signed_in: bool,
    /// Głosy, które obsługuje ta wersja, z domyślnym na początku.
    pub voices: Vec<String>,
}

/// Czy da się rozmawiać. Uruchamia na chwilę Codexa, więc czeka do kilku sekund.
pub fn account() -> Result<Account, String> {
    const HELLO: u64 = 1;
    const ACCOUNT: u64 = 2;
    const VOICES: u64 = 3;

    let (process, mut output) = Process::start(None, None, &env::temp_dir().join("dockyard-codex"), "")?;
    let (sender, lines) = channel();
    thread::spawn(move || {
        for line in output.lines() {
            if sender.send(line).is_err() {
                return;
            }
        }
    });
    process.write(protocol::hello(HELLO));

    let (mut signed_in, mut voices) = (None, None);
    let since = Instant::now();
    while signed_in.is_none() || voices.is_none() {
        let left = LIMIT.saturating_sub(since.elapsed());
        let line = lines.recv_timeout(left).map_err(|e| match e {
            std::sync::mpsc::RecvTimeoutError::Timeout => trouble::offline(),
            std::sync::mpsc::RecvTimeoutError::Disconnected => trouble::outdated(),
        })?;
        let Some(Message::Reply { id, result }) = protocol::parse(&line) else { continue };
        let result = result.map_err(|reason| trouble::explain(&Value::Null, &reason, None).message)?;
        match id {
            HELLO => {
                process.write(protocol::hello_done());
                process.write(protocol::request(ACCOUNT, "account/read", json!({ "refreshToken": false })));
                process.write(protocol::request(VOICES, "thread/realtime/listVoices", json!({})));
            }
            ACCOUNT => signed_in = Some(result["account"]["type"] == "chatgpt"),
            VOICES => voices = Some(ordered(&result["voices"]["v3"]).ok_or_else(trouble::outdated)?),
            _ => {}
        }
    }
    Ok(Account { signed_in: signed_in.unwrap_or_default(), voices: voices.unwrap_or_default() })
}

/// `None`, gdy ta wersja nie zna rozmowy, której używamy.
fn ordered(voices: &Value) -> Option<Vec<String>> {
    let mut voices: Vec<String> = voices.as_array()?.iter().map(|voice| text(voice).to_owned()).collect();
    voices.sort_by_key(|voice| voice != settings::VOICE);
    (!voices.is_empty()).then_some(voices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_voice_goes_first() {
        let voices = ordered(&json!(["juniper", "sol", "cove", "vale"]));
        assert_eq!(voices.unwrap(), ["cove", "juniper", "sol", "vale"]);
        assert_eq!(ordered(&json!([])), None);
        assert_eq!(ordered(&Value::Null), None);
    }
}
