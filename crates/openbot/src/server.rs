//! OpenBot na innym komputerze. Człowiek tworzy w nim połączenie („MCP access”) i wkleja jego adres i klucz.
//! Klucz może pozwalać na więcej, ale stąd wychodzi tylko pytanie o agentów, polecenie człowieka dla jednego z nich
//! i pytanie o odpowiedź na nie. Rozmowę z agentem prowadzoną w OpenBocie widać dopiero wtedy, gdy człowiek zaznaczył
//! w połączeniu uprawnienie „Chats”.

use crate::{is_plain, label, seconds, Agent, Status, Trouble, MOST};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    fmt, thread,
    time::{Duration, Instant},
};
use windows::{
    core::{Result as WinResult, HSTRING},
    Foundation::Uri,
    Storage::Streams::{Buffer, DataReader, InputStreamOptions, UnicodeEncoding},
    Web::Http::{
        Filters::{HttpBaseProtocolFilter, HttpCacheReadBehavior, HttpCacheWriteBehavior, HttpCookieUsageBehavior},
        Headers::HttpCredentialsHeaderValue,
        HttpClient, HttpCompletionOption, HttpMethod, HttpRequestMessage, HttpStringContent,
    },
};
use windows_future::AsyncStatus;

/// Większej odpowiedzi OpenBot przez swój publiczny adres nie wyśle.
const LARGEST: usize = 2 << 20;
const PIECE: u32 = 64 * 1024;
/// Tyle znaków ma klucz.
const KEY: usize = 43;

/// Połączenie. Klucza nie da się wypisać przez pomyłkę.
#[derive(Clone, PartialEq)]
pub struct Link {
    pub(crate) address: String,
    pub(crate) key: String,
}

impl fmt::Debug for Link {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Link({})", self.host())
    }
}

/// Co jest nie tak z tym, co wklejono.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wrong {
    Address,
    /// Adres działa tylko na komputerze serwera.
    Local,
    Key,
}

impl Link {
    pub fn new(address: &str, key: &str) -> Result<Self, Wrong> {
        let (address, key) = (address.trim(), key.trim());
        let key = key.strip_prefix("Bearer ").unwrap_or(key).trim();
        let uri = Some(address).filter(|address| address.len() <= 400 && !address.contains(|c: char| c.is_whitespace() || c.is_control()));
        let uri = uri.and_then(|address| Uri::CreateUri(&HSTRING::from(address)).ok()).ok_or(Wrong::Address)?;
        let part = |text: WinResult<HSTRING>| text.map(|text| text.to_string()).unwrap_or_default();
        let host = part(uri.Host());
        if ["127.0.0.1", "localhost", "[::1]", "::1"].contains(&host.as_str()) {
            return Err(Wrong::Local);
        }
        let bare = [uri.UserName(), uri.Password(), uri.Query(), uri.Fragment()].into_iter().all(|text| part(text).is_empty());
        // Bez szyfrowania klucz zobaczyłby każdy po drodze.
        if part(uri.SchemeName()) != "https" || host.is_empty() || !bare {
            return Err(Wrong::Address);
        }
        if key.len() != KEY || !key.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) {
            return Err(Wrong::Key);
        }
        Ok(Self { address: address.into(), key: key.into() })
    }

    /// Sam komputer, bez reszty adresu.
    pub fn host(&self) -> String {
        Uri::CreateUri(&HSTRING::from(&self.address)).and_then(|uri| uri.Host()).map(|host| host.to_string()).unwrap_or_default()
    }
}

/// Agenci, których obejmuje klucz.
pub fn agents(link: &Link, limit: Duration) -> Result<Vec<Agent>, Trouble> {
    read(&call(link, "list_agents", json!({}), limit)?)
}

/// Do kogo idzie polecenie: nowe zadanie agenta albo dalszy ciąg zadania zaczętego stąd.
#[derive(Clone, Copy, Debug)]
pub enum To<'a> {
    Agent(&'a str),
    Task(&'a str),
}

/// Co dzieje się z poleceniem.
#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    Going,
    /// Agent pyta o coś, na co odpowiada się tylko w OpenBocie.
    NeedsPerson,
    /// Odpowiedź. Agent mógł też skończyć bez słowa.
    Done(Option<String>),
    Failed,
}

/// Dlaczego się nie udało.
#[derive(Clone, Debug, PartialEq)]
pub enum No {
    /// Kłopot z połączeniem. Nie wiadomo, czy polecenie dotarło.
    Trouble(Trouble),
    /// OpenBot odmówił i podał powód, na przykład `rate_limited`.
    Code(String),
}

/// Przyjęte polecenie. `receipt` służy do pytania o odpowiedź i do dalszej rozmowy.
#[derive(Clone, Debug, PartialEq)]
pub struct Sent {
    pub receipt: String,
    pub stage: Stage,
}

/// Wysyła polecenie. `request` ma być inny dla każdego polecenia, ale ten sam przy powtórce: OpenBot nie wykona go wtedy dwa razy.
pub fn send(link: &Link, to: To, text: &str, request: &str, limit: Duration) -> Result<Sent, No> {
    let (tool, arguments) = match to {
        To::Agent(id) => ("start_task", json!({ "agentId": id, "text": text, "requestId": request })),
        To::Task(task) => ("send_task_message", json!({ "taskRef": task, "text": text, "requestId": request })),
    };
    let answer = content(&call(link, tool, arguments, limit).map_err(No::Trouble)?)?;
    let receipt = answer["receipt"].as_str().filter(|receipt| is_plain(receipt)).ok_or(No::Trouble(Trouble::Unclear))?.to_owned();
    Ok(Sent { receipt, stage: stage(&answer) })
}

/// Tyle OpenBot potrafi poczekać z odpowiedzią na `wait_for_task`.
const PATIENCE: u64 = 25;

/// Co z poleceniem. `patient`: serwer sam poczeka chwilę na odpowiedź agenta.
pub fn answer(link: &Link, receipt: &str, patient: bool, limit: Duration) -> Result<Stage, No> {
    let (tool, arguments) = if patient { ("wait_for_task", json!({ "receipt": receipt, "seconds": PATIENCE })) } else { ("get_task_result", json!({ "receipt": receipt })) };
    let limit = if patient { limit + Duration::from_secs(PATIENCE) } else { limit };
    content(&call(link, tool, arguments, limit).map_err(No::Trouble)?).map(|answer| stage(&answer))
}

fn stage(from: &Value) -> Stage {
    match from["state"].as_str() {
        Some("queued" | "starting" | "running") => Stage::Going,
        Some("waiting_for_person") => Stage::NeedsPerson,
        Some("completed") => Stage::Done(from["answer"].as_str().map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned)),
        _ => Stage::Failed,
    }
}

/// Treść odpowiedzi narzędzia albo powód odmowy.
fn content(answer: &Value) -> Result<Value, No> {
    let result = &answer["result"];
    if result["isError"] == true {
        let code = result["content"][0]["text"].as_str().unwrap_or_default();
        return Err(No::Code(code.chars().take(80).collect()));
    }
    Some(&result["structuredContent"]).filter(|content| content.is_object()).cloned().ok_or(No::Trouble(Trouble::Unclear))
}

/// Kto napisał wiadomość. Te słowa czyta `face::openbot::talk`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum By {
    Person,
    Agent,
    /// Inny agent, który o coś poprosił tego.
    Other,
    /// Sam OpenBot.
    System,
}

/// Wiadomość z głównej rozmowy agenta w OpenBocie.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Line {
    pub id: String,
    pub by: By,
    pub text: String,
    /// W sekundach od 1970 roku.
    pub at: u64,
    /// To samo dokładniej, tak jak podał serwer. Służy tylko do układania po kolei.
    #[serde(skip)]
    pub stamp: String,
}

/// Wiadomości od najnowszej i miejsce, od którego są starsze.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub lines: Vec<Line>,
    pub next: Option<String>,
}

/// Czy człowiek pozwolił temu połączeniu na rozmowy. Klucza raz utworzonego nie da się w OpenBocie zmienić.
pub fn has_chats(link: &Link, limit: Duration) -> Result<bool, Trouble> {
    let answer = ask(link, "tools/list", json!({}), limit)?;
    let tools = answer["result"]["tools"].as_array().ok_or(Trouble::Unclear)?;
    let has = |name: &str| tools.iter().any(|tool| tool["name"] == name);
    Ok(has("search_chat") && has("send_chat_message"))
}

/// Wiadomości z rozmowy agenta, w których jest `part`. Całej rozmowy naraz OpenBot nie daje.
pub fn chat(link: &Link, agent: &str, part: &str, from: Option<&str>, count: u32, limit: Duration) -> Result<Page, No> {
    let mut arguments = json!({ "agentId": agent, "query": part, "limit": count });
    if let Some(from) = from {
        arguments["cursor"] = from.into();
    }
    let answer = content(&call(link, "search_chat", arguments, limit).map_err(No::Trouble)?)?;
    let lines = answer["results"].as_array().ok_or(No::Trouble(Trouble::Unclear))?.iter().filter_map(line).collect();
    Ok(Page { lines, next: answer["nextCursor"].as_str().map(str::to_owned) })
}

fn line(from: &Value) -> Option<Line> {
    let stamp = from["createdAt"].as_str()?.to_owned();
    let by = match from["author"].as_str()? {
        "user" => By::Person,
        "assistant" => By::Agent,
        "agent" => By::Other,
        _ => By::System,
    };
    let text = from["text"].as_str().map(str::trim).filter(|text| !text.is_empty())?.to_owned();
    Some(Line { id: from["id"].as_str()?.to_owned(), by, text, at: seconds(&stamp)?, stamp })
}

/// Wysyła wiadomość do głównej rozmowy agenta, tej samej, którą widać w OpenBocie. Zwraca jej numer; przy powtórce OpenBot go nie podaje.
pub fn say(link: &Link, agent: &str, text: &str, request: &str, limit: Duration) -> Result<Option<String>, No> {
    let answer = content(&call(link, "send_chat_message", json!({ "agentId": agent, "text": text, "requestId": request }), limit).map_err(No::Trouble)?)?;
    Ok(answer["messageId"].as_str().map(str::to_owned))
}

fn call(link: &Link, tool: &str, arguments: Value, limit: Duration) -> Result<Value, Trouble> {
    ask(link, "tools/call", json!({ "name": tool, "arguments": arguments }), limit)
}

fn ask(link: &Link, method: &str, params: Value, limit: Duration) -> Result<Value, Trouble> {
    let question = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    let (status, text) = post(link, &question.to_string(), Instant::now() + limit)?;
    match status {
        200 => serde_json::from_slice(&text).map_err(|_| Trouble::Unclear),
        401 | 403 | 404 | 410 => Err(Trouble::Refused),
        408 | 429 | 500..=599 => Err(Trouble::Away),
        _ => Err(Trouble::Unclear),
    }
}

fn read(answer: &Value) -> Result<Vec<Agent>, Trouble> {
    let result = &answer["result"];
    if result["isError"] == true {
        return Err(Trouble::Unclear);
    }
    let list = result["structuredContent"]["agents"].as_array().ok_or(Trouble::Unclear)?;
    let agents: Vec<_> = list.iter().filter(|one| one["deleting"] != true).filter_map(agent).take(MOST).collect();
    if agents.is_empty() {
        return Err(Trouble::NotAllowed);
    }
    Ok(agents)
}

/// Serwer mówi tylko, czy agent jest zajęty. O zadaniach i o tym, czy na kogoś czeka, nic tu nie wiadomo.
fn agent(from: &Value) -> Option<Agent> {
    let status = from["busy"].as_bool().map(|busy| if busy { Status::Working } else { Status::Ready });
    let id = from["id"].as_str().filter(|id| is_plain(id))?.to_owned();
    Some(Agent { id, name: label(&from["name"]), status, since: None, routines: Vec::new(), unsure: false })
}

/// Czeka na operację Windows nie dłużej niż do `until`.
macro_rules! wait {
    ($operation:expr, $until:expr) => {{
        let operation = $operation.map_err(away)?;
        let mut nap = Duration::from_millis(10);
        while operation.Status().map_err(away)? == AsyncStatus::Started {
            if Instant::now() >= $until {
                let _ = operation.Cancel();
                return Err(Trouble::Away);
            }
            thread::sleep(nap);
            nap = (nap * 5 / 4).min(Duration::from_millis(250)); // na odpowiedź agenta czeka się długo
        }
        operation.GetResults().map_err(away)?
    }};
}

fn away(_: windows::core::Error) -> Trouble {
    Trouble::Away
}

/// Przez WinRT, bo bierze ustawienia sieci i pośrednika z Windows.
fn post(link: &Link, body: &str, until: Instant) -> Result<(i32, Vec<u8>), Trouble> {
    let ask = || -> WinResult<_> {
        let filter = HttpBaseProtocolFilter::new()?;
        filter.SetAllowAutoRedirect(false)?; // klucz idzie tylko tam, gdzie wskazał człowiek
        filter.SetAllowUI(false)?;
        filter.SetCookieUsageBehavior(HttpCookieUsageBehavior::NoCookies)?;
        let cache = filter.CacheControl()?;
        cache.SetReadBehavior(HttpCacheReadBehavior::NoCache)?;
        cache.SetWriteBehavior(HttpCacheWriteBehavior::NoCache)?;
        let request = HttpRequestMessage::Create(&HttpMethod::Post()?, &Uri::CreateUri(&HSTRING::from(&link.address))?)?;
        let headers = request.Headers()?;
        headers.SetAuthorization(&HttpCredentialsHeaderValue::CreateFromSchemeWithToken(&"Bearer".into(), &HSTRING::from(&link.key))?)?;
        headers.TryAppendWithoutValidation(&"Accept".into(), &"application/json, text/event-stream".into())?;
        request.SetContent(&HttpStringContent::CreateFromStringWithEncodingAndMediaType(&HSTRING::from(body), UnicodeEncoding::Utf8, &"application/json".into())?)?;
        Ok((HttpClient::Create(&filter)?, request))
    };
    let (client, request) = ask().map_err(|_| Trouble::Unclear)?;
    let response = wait!(client.SendRequestWithOptionAsync(&request, HttpCompletionOption::ResponseHeadersRead), until);
    let status = response.StatusCode().map_err(away)?.0;
    if status != 200 {
        return Ok((status, Vec::new()));
    }
    let stream = wait!(response.Content().map_err(away)?.ReadAsInputStreamAsync(), until);
    let buffer = Buffer::Create(PIECE).map_err(away)?;
    let mut text = Vec::new();
    loop {
        let piece = wait!(stream.ReadAsync(&buffer, PIECE, InputStreamOptions::Partial), until);
        let length = piece.Length().map_err(away)? as usize;
        if length == 0 {
            return Ok((status, text));
        }
        if text.len() + length > LARGEST {
            return Err(Trouble::Unclear);
        }
        let from = text.len();
        text.resize(from + length, 0);
        DataReader::FromBuffer(&piece).and_then(|reader| reader.ReadBytes(&mut text[from..])).map_err(away)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };

    const SECOND: Duration = Duration::from_secs(5);

    fn key() -> String {
        "aB3-_".repeat(9)[..KEY].into()
    }

    #[test]
    fn takes_only_a_safe_address_and_a_whole_key() {
        let good = "https://signal.example.org/v1/mcp/mcp-abc";
        let link = Link::new(&format!(" {good}\n"), &format!("Bearer {}\r\n", key())).unwrap();
        assert_eq!((link.address.as_str(), link.key.as_str(), link.host().as_str()), (good, key().as_str(), "signal.example.org"));
        assert!(!format!("{link:?}").contains(&key()) && !format!("{link:?}").contains("mcp-abc"));
        for wrong in ["", "signal.example.org", "http://signal.example.org/mcp", "https://a:b@example.org/mcp", "https://example.org/mcp?key=1", "https://example.org/mcp#a", "https://example.org/a b", "file:///c:/a", "https://"] {
            assert_eq!(Link::new(wrong, &key()), Err(Wrong::Address), "{wrong}");
        }
        for local in ["http://127.0.0.1:28418/mcp", "http://localhost:28418/mcp"] {
            assert_eq!(Link::new(local, &key()), Err(Wrong::Local), "{local}");
        }
        for wrong in ["", "abc", &key()[1..], &format!("{}a", key()), &format!("{}\u{17c}", &key()[2..])] {
            assert_eq!(Link::new(good, wrong), Err(Wrong::Key), "{wrong}");
        }
    }

    #[test]
    fn reads_who_is_busy() {
        let said = |agents: Value| read(&json!({ "result": { "structuredContent": { "agents": agents } } }));
        let list = said(json!([{ "id": "agent-1", "name": " Ada\n", "busy": true }, { "id": "agent-2", "busy": false }, { "id": "agent-3", "name": "Bot" }, { "id": "agent-4", "busy": true, "deleting": true }, { "name": "x" }, 7])).unwrap();
        let short: Vec<_> = list.iter().map(|one| (one.id.as_str(), one.name.as_deref(), one.status)).collect();
        assert_eq!(short, [("agent-1", Some("Ada"), Some(Status::Working)), ("agent-2", None, Some(Status::Ready)), ("agent-3", Some("Bot"), None)]);
        assert_eq!(said(json!([])), Err(Trouble::NotAllowed));
        for strange in [json!({}), json!(null), json!({ "error": { "code": 1 } }), json!({ "result": { "isError": true, "structuredContent": { "agents": [{ "id": "a" }] } } })] {
            assert_eq!(read(&strange), Err(Trouble::Unclear), "{strange}");
        }
    }

    /// Udawany serwer: odpowiada raz i oddaje to, o co go zapytano.
    fn once(answer: String) -> (Link, thread::JoinHandle<String>) {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let link = Link { address: format!("http://{}/v1/mcp/mcp-abc", server.local_addr().unwrap()), key: key() };
        let asked = thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            stream.set_read_timeout(Some(SECOND)).unwrap();
            let (mut text, mut piece) = (String::new(), [0; 4096]);
            while !(text.contains("tools/call\"") || text.contains("tools/list\"")) || !text.ends_with("}}") {
                let read = stream.read(&mut piece).unwrap();
                assert!(read > 0, "{text}");
                text.push_str(&String::from_utf8_lossy(&piece[..read]));
            }
            let _ = stream.write_all(answer.as_bytes());
            text
        });
        (link, asked)
    }

    fn http(status: &str, body: &str) -> String {
        format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
    }

    #[test]
    fn asks_one_question_with_the_key() {
        let body = json!({ "jsonrpc": "2.0", "id": 1, "result": { "structuredContent": { "agents": [{ "id": "a", "name": "Żaneta", "busy": true }] } } }).to_string();
        let (link, asked) = once(http("200 OK", &body));
        let found = agents(&link, SECOND).unwrap();
        assert_eq!((found.len(), found[0].name.as_deref()), (1, Some("Żaneta")));
        let asked = asked.join().unwrap();
        let (head, question) = asked.split_once("\r\n\r\n").unwrap();
        let head = head.to_lowercase();
        assert!(head.starts_with("post /v1/mcp/mcp-abc http/1.1") && head.contains(&format!("authorization: bearer {}", key().to_lowercase())), "{head}");
        assert!(head.contains("content-type: application/json") && head.contains("text/event-stream") && !head.contains("origin:") && !head.contains("cookie:"), "{head}");
        let question: Value = serde_json::from_str(question).unwrap();
        assert_eq!((&question["method"], &question["params"]["name"]), (&json!("tools/call"), &json!("list_agents")));
    }

    #[test]
    fn sends_an_order_and_reads_the_answer() {
        let reply = |content: Value| http("200 OK", &json!({ "result": { "structuredContent": content } }).to_string());
        let params = |asked: thread::JoinHandle<String>| serde_json::from_str::<Value>(asked.join().unwrap().split_once("\r\n\r\n").unwrap().1).unwrap()["params"].clone();
        let (link, asked) = once(reply(json!({ "taskRef": "r-1", "receipt": "r-1", "state": "queued" })));
        assert_eq!(send(&link, To::Agent("a"), "Zrób \"to\"", "q-1", SECOND), Ok(Sent { receipt: "r-1".into(), stage: Stage::Going }));
        assert_eq!(params(asked), json!({ "name": "start_task", "arguments": { "agentId": "a", "text": "Zrób \"to\"", "requestId": "q-1" } }));
        let (link, asked) = once(reply(json!({ "taskRef": "r-1", "receipt": "r-2", "state": "running" })));
        assert_eq!(send(&link, To::Task("r-1"), "Dalej", "q-2", SECOND).unwrap().receipt, "r-2");
        assert_eq!(params(asked), json!({ "name": "send_task_message", "arguments": { "taskRef": "r-1", "text": "Dalej", "requestId": "q-2" } }));
        let (link, asked) = once(reply(json!({ "receipt": "r-2", "state": "completed", "answer": " Gotowe.\n", "files": [] })));
        assert_eq!(answer(&link, "r-2", true, SECOND), Ok(Stage::Done(Some("Gotowe.".into()))));
        assert_eq!(params(asked), json!({ "name": "wait_for_task", "arguments": { "receipt": "r-2", "seconds": PATIENCE } }));
        let (link, asked) = once(http("200 OK", &json!({ "result": { "isError": true, "content": [{ "type": "text", "text": "rate_limited" }] } }).to_string()));
        assert_eq!(answer(&link, "r-2", false, SECOND), Err(No::Code("rate_limited".into())));
        assert_eq!(params(asked)["name"], "get_task_result");
        let (link, asked) = once(http("503 Service Unavailable", ""));
        assert_eq!(send(&link, To::Agent("a"), "x", "q", SECOND), Err(No::Trouble(Trouble::Away)));
        asked.join().unwrap();
    }

    /// Bez „Chats” OpenBot nie ma dla nas tych narzędzi, więc wystarczy spojrzeć na ich listę.
    #[test]
    fn knows_whether_chats_are_allowed() {
        let tools = |names: &[&str]| http("200 OK", &json!({ "result": { "tools": names.iter().map(|name| json!({ "name": name })).collect::<Vec<_>>() } }).to_string());
        for (names, wanted) in [(&["list_agents", "search_chat", "send_chat_message"][..], true), (&["list_agents", "start_task"], false), (&["search_chat"], false)] {
            let (link, asked) = once(tools(names));
            assert_eq!(has_chats(&link, SECOND), Ok(wanted), "{names:?}");
            assert!(asked.join().unwrap().contains("tools/list"));
        }
        let (link, asked) = once(http("401 Unauthorized", ""));
        assert_eq!(has_chats(&link, SECOND), Err(Trouble::Refused));
        asked.join().unwrap();
    }

    #[test]
    fn reads_a_conversation_and_writes_in_it() {
        let reply = |content: Value| http("200 OK", &json!({ "result": { "structuredContent": content } }).to_string());
        let params = |asked: thread::JoinHandle<String>| serde_json::from_str::<Value>(asked.join().unwrap().split_once("\r\n\r\n").unwrap().1).unwrap()["params"].clone();
        let one = |id: &str, author: &str, text: &str| json!({ "id": id, "author": author, "text": text, "createdAt": "2026-12-26T10:20:00.250Z" });
        let strange = [json!(7), json!({ "id": "x", "author": "user", "text": "bez daty" }), one("y", "assistant", "  ")];
        let results: Vec<_> = [one("m-4", "assistant", " Gotowe.\n"), one("m-3", "user", "Zrób"), one("m-2", "agent", "Pomóż"), one("m-1", "system", "Limit")].into_iter().chain(strange).collect();
        let (link, asked) = once(reply(json!({ "results": results, "nextCursor": "dalej" })));
        let page = chat(&link, "a", "r", None, 20, SECOND).unwrap();
        let short: Vec<_> = page.lines.iter().map(|line| (line.id.as_str(), line.by, line.text.as_str(), line.at)).collect();
        assert_eq!(short, [("m-4", By::Agent, "Gotowe.", 1_798_280_400), ("m-3", By::Person, "Zrób", 1_798_280_400), ("m-2", By::Other, "Pomóż", 1_798_280_400), ("m-1", By::System, "Limit", 1_798_280_400)]);
        assert_eq!((page.next.as_deref(), page.lines[0].stamp.as_str()), (Some("dalej"), "2026-12-26T10:20:00.250Z"));
        assert_eq!(params(asked), json!({ "name": "search_chat", "arguments": { "agentId": "a", "query": "r", "limit": 20 } }));
        let (link, asked) = once(reply(json!({ "results": [], "nextCursor": null })));
        assert_eq!(chat(&link, "a", "r", Some("dalej"), 20, SECOND), Ok(Page::default()));
        assert_eq!(params(asked)["arguments"]["cursor"], "dalej");
        let (link, asked) = once(reply(json!({ "messageId": "m-5", "deliveries": [] })));
        assert_eq!(say(&link, "a", "Dalej", "q-1", SECOND), Ok(Some("m-5".into())));
        assert_eq!(params(asked), json!({ "name": "send_chat_message", "arguments": { "agentId": "a", "text": "Dalej", "requestId": "q-1" } }));
        let (link, asked) = once(reply(json!({ "alreadyApplied": true })));
        assert_eq!(say(&link, "a", "Dalej", "q-1", SECOND), Ok(None));
        asked.join().unwrap();
    }

    #[test]
    fn knows_every_stage() {
        for (state, wanted) in [("queued", Stage::Going), ("starting", Stage::Going), ("running", Stage::Going), ("waiting_for_person", Stage::NeedsPerson), ("completed", Stage::Done(None)), ("failed", Stage::Failed), ("cancelled", Stage::Failed), ("coś nowego", Stage::Failed)] {
            assert_eq!(stage(&json!({ "state": state, "answer": null })), wanted, "{state}");
        }
        assert_eq!(content(&json!({ "error": { "code": 1 } })), Err(No::Trouble(Trouble::Unclear)));
    }

    #[test]
    fn says_why_there_is_no_list() {
        for (status, trouble) in [("401 Unauthorized", Trouble::Refused), ("404 Not Found", Trouble::Refused), ("503 Service Unavailable", Trouble::Away), ("429 Too Many Requests", Trouble::Away), ("400 Bad Request", Trouble::Unclear), ("200 OK", Trouble::Unclear)] {
            let (link, asked) = once(http(status, "nie"));
            assert_eq!(agents(&link, SECOND), Err(trouble), "{status}");
            asked.join().unwrap();
        }
    }

    #[test]
    fn the_key_does_not_follow_to_another_address() {
        let other = TcpListener::bind("127.0.0.1:0").unwrap();
        other.set_nonblocking(true).unwrap();
        let (link, asked) = once(format!("HTTP/1.1 307 Temporary Redirect\r\nLocation: http://{}/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n", other.local_addr().unwrap()));
        assert_eq!(agents(&link, SECOND), Err(Trouble::Unclear));
        asked.join().unwrap();
        assert!(other.accept().is_err());
    }

    #[test]
    fn does_not_wait_forever() {
        let silent = TcpListener::bind("127.0.0.1:0").unwrap();
        let link = Link { address: format!("http://{}/", silent.local_addr().unwrap()), key: key() };
        let since = Instant::now();
        assert_eq!(agents(&link, Duration::from_millis(300)), Err(Trouble::Away));
        assert!(since.elapsed() < Duration::from_secs(3));
    }
}
