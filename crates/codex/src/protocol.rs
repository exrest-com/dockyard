//! Format rozmowy z `codex app-server`: JSON po wierszu, prośby z numerem i powiadomienia bez niego.
//! Sprawdzony z wersją 0.163.0-alpha.10; pól, których nie znamy, nie czytamy.

use serde_json::{json, Value};

/* ---- wysyłanie ---- */

pub fn request(id: u64, method: &str, params: Value) -> String {
    json!({ "id": id, "method": method, "params": params }).to_string()
}

pub fn hello(id: u64) -> String {
    let client = json!({ "name": "dockyard", "title": "Dockyard", "version": env!("CARGO_PKG_VERSION") });
    // Bez tej zgody Codex odrzuca wszystko, co dotyczy rozmowy na żywo.
    request(id, "initialize", json!({ "clientInfo": client, "capabilities": { "experimentalApi": true } }))
}

pub fn hello_done() -> String {
    json!({ "method": "initialized" }).to_string()
}

/// Odmowa na każdą prośbę Codexa. O zgodę na działanie pyta człowieka sam Dockyard, więc tutaj
/// nie ma czego zatwierdzać.
pub fn refuse(id: &Value, method: &str) -> String {
    let result = match method {
        "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => json!({ "decision": "decline" }),
        "execCommandApproval" | "applyPatchApproval" => json!({ "decision": "abort" }),
        "item/permissions/requestApproval" => json!({ "permissions": {}, "scope": "turn" }),
        "mcpServer/elicitation/request" => json!({ "action": "decline", "content": null, "_meta": null }),
        "item/tool/requestUserInput" => json!({ "answers": {} }),
        "item/tool/call" => json!({ "contentItems": [], "success": false }),
        _ => return json!({ "id": id, "error": { "code": -32601, "message": "not supported" } }).to_string(),
    };
    json!({ "id": id, "result": result }).to_string()
}

/* ---- odbieranie ---- */

#[derive(Debug, PartialEq)]
pub enum Message {
    /// Wynik naszej prośby albo treść błędu.
    Reply { id: u64, result: Result<Value, String> },
    /// Codex czegoś chce od nas.
    Request { id: Value, method: String },
    Notice { method: String, params: Value },
}

pub fn parse(line: &str) -> Option<Message> {
    let mut message: Value = serde_json::from_str(line).ok()?;
    let id = message.get("id").filter(|id| !id.is_null()).cloned();
    let method = message["method"].as_str().map(str::to_owned);
    match (id, method) {
        (Some(id), Some(method)) => Some(Message::Request { id, method }),
        (None, Some(method)) => Some(Message::Notice { method, params: message["params"].take() }),
        (Some(id), None) => {
            let result = match message.get("error") {
                Some(error) => Err(text(&error["message"]).to_owned()),
                None => Ok(message["result"].take()),
            };
            Some(Message::Reply { id: id.as_u64()?, result })
        }
        (None, None) => None,
    }
}

pub fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_agrees_to_anything() {
        for method in [
            "item/commandExecution/requestApproval",
            "item/fileChange/requestApproval",
            "item/permissions/requestApproval",
            "item/tool/requestUserInput",
            "item/tool/call",
            "mcpServer/elicitation/request",
            "execCommandApproval",
            "applyPatchApproval",
            "account/chatgptAuthTokens/refresh",
            "coś/nowego",
        ] {
            let answer = refuse(&json!("abc"), method);
            assert!(!answer.contains("accept") && !answer.contains("approved") && !answer.contains("true"), "{answer}");
            assert_eq!(serde_json::from_str::<Value>(&answer).unwrap()["id"], "abc");
        }
    }

    #[test]
    fn tells_messages_apart() {
        let reply = |result| Some(Message::Reply { id: 7, result });
        assert_eq!(parse(r#"{"id":7,"result":{"a":1}}"#), reply(Ok(json!({ "a": 1 }))));
        assert_eq!(parse(r#"{"id":7,"error":{"code":-1,"message":"źle"}}"#), reply(Err("źle".into())));
        assert_eq!(
            parse(r#"{"id":"x","method":"item/tool/call","params":{}}"#),
            Some(Message::Request { id: json!("x"), method: "item/tool/call".into() })
        );
        assert_eq!(
            parse(r#"{"method":"turn/started","params":{"b":2}}"#),
            Some(Message::Notice { method: "turn/started".into(), params: json!({ "b": 2 }) })
        );
        for line in ["", "nie json", "[]", "{}", "7", r#"{"id":null}"#, r#"{"id":"obcy","result":1}"#] {
            assert_eq!(parse(line), None, "{line}");
        }
    }
}
