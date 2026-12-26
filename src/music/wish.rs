//! Rozpoznaje w rozmowie prośbę o muzykę albo film z YouTube, żeby Dockyard spełnił ją sam. Modele OpenAI
//! często odmawiają puszczenia znanego utworu, choć w przeglądarce człowieka to zwykłe naciśnięcie odtwarzania.
//!
//! Wątpliwości rozstrzygamy na korzyść pomocnika: lepiej, żeby on spróbował, niż żebyśmy zamiast
//! „włącz Discorda” szukali Discorda na YouTube.

use codex::Claim;
use serde_json::{json, Value};

// Polskie słowa, po których poznajemy prośbę. Po angielsku rozpoznaje ją sam pomocnik i oddaje nam jako `PLAY:`: takie słowa
// jak „the”, „on” albo „stop” są w tytułach, więc na tych listach psułyby też polskie prośby. Bez tłumaczenia od tego miejsca.
/// „Puść” bez dodatków to muzyka albo film…
const PLAY: &[&str] = &["pusc", "puscic", "puszczaj", "puszczac", "zapusc", "zapuscic", "zagraj", "zagrac", "graj", "posluchac"];
/// …a „włącz” dopiero wtedy, gdy mowa o muzyce albo o YouTube.
const START: &[&str] =
    &["wlacz", "wlaczyc", "zalacz", "zalaczyc", "odpal", "odpalic", "uruchom", "uruchomic", "odtworz", "odtworzyc", "dawaj"];
const STOP: &[&str] = &["zatrzymaj", "wstrzymaj", "zapauzuj", "spauzuj", "wylacz", "wylaczyc", "stopuj", "pauza"];
/// Początki czasowników, od których zaczyna się inne polecenie.
const ORDER: &[&str] = &[
    "otworz", "zamkn", "zrob", "ustaw", "scisz", "wycisz", "poglosn", "podglosn", "zwieksz", "zmniejsz", "zminimaliz", "zmaksymaliz", "schowa",
    "przelacz", "przenies", "wysl", "wysyl", "napisz", "napisac", "wpis", "pokaz", "znajdz", "znalezc", "wyszuk", "poszuk", "szukaj", "sprawdz",
    "powiedz", "przypomn", "dodaj", "dodac", "usun", "klikn", "zablok", "uspij", "przeczyt", "odczyt", "czytaj", "zadzwon", "skopiuj", "kopiuj",
    "wklej", "wejdz", "wyjdz", "odpisz", "odpowiedz", "zalogu", "wylogu", "pobierz", "zainstal", "odinstal", "przewin", "cofnij", "zapisz",
    "nagraj", "wydruk", "drukuj", "zamow", "umow", "zaplanuj", "policz", "przetlumacz", "opowiedz", "wytlumacz", "daj", "zmien", "wylacz",
];
/// Po tych słowach „puść” to treść wiadomości albo opowieść, a nie polecenie.
const QUOTE: &[&str] = &["napis", "wysl", "powiedz", "powiedzial", "przypomn", "mowil", "mowi", "zapisz", "wpis", "dodaj", "zanotuj", "odpisz"];
/// „Jutro puść…”, „jak skończy się film, puść…”: Dockyard puszcza tylko od razu.
const LATER: &[&str] = &["jutro", "pojutrze", "wieczorem", "rano", "pozniej", "jak", "jesli", "jezeli", "gdy", "kiedy", "dopiero", "zanim", "dopoki"];
const ASK: &[&str] = &["co", "jaka", "jaki", "jakie", "ile", "kiedy", "gdzie", "ktora", "kto", "czemu", "dlaczego"];
const JOIN: &[&str] = &["i", "a", "oraz", "potem", "nastepnie", "pozniej", "tez"];
/// Przy bezokoliczniku: „możesz puścić”, ale nie „co by tu puścić”.
const WISH: &[&str] = &["mozesz", "moglabys", "moglbys", "chce", "chcialbym", "chcialabym", "prosze", "da", "wez", "mozna", "bym"];
/// Słowa bez znaczenia dla szukania, na początku i na końcu.
const FILLER: &[&str] = &[
    "mi", "nam", "mnie", "prosze", "teraz", "moze", "to", "ten", "ta", "te", "tego", "taki", "taka", "takie", "jakis", "jakas", "jakies", "jakiegos",
    "sobie", "no", "tam", "tu", "wiec", "jeszcze", "od", "dobra", "dobrze", "okej", "ok", "dzieki", "dziekuje", "a", "i", "ze", "juz", "zaraz",
    "szybko", "tylko", "po", "prostu", "inny", "inna", "cos", "hej", "sluchaj", "tak", "o", "czy",
];
const LINK: &[&str] = &["na", "z", "ze", "w", "we", "przez", "do"];
const SOUND: &[&str] = &["muzy", "piosen", "utwor", "kawalek", "kawalk", "teledysk", "przeboj", "playlist", "soundtrack", "ballad", "singiel"];
/// Nazwa rodzajowa, po której zwykle pada właściwy tytuł.
const KIND: &[&str] = &["piosenke", "piosenka", "utwor", "kawalek", "muzyke", "muzyka", "muzyki", "numer", "nute", "film", "filmik", "klip", "wideo", "video"];
/// Same z siebie nic nie znaczą: który film, od którego miejsca.
const VAGUE: &[&str] = &["raz", "poczatku", "nowa", "nowo", "dalej", "moj", "moja", "moje", "swoj", "losowy", "losowa", "ulubiony", "ulubiona", "ulubiona"];
const WHICH: &[&str] = &["pierwsz", "drugi", "druga", "trzeci", "ostatni", "nastepn", "kolejn", "poprzedn"];
/// Strony i miejsca, których szukanie na YouTube nie zastąpi: całe słowa i początki.
const PLACES: &[&str] = &["radio", "radia", "prime", "cda", "tvp", "hbo", "vlc", "aeri", "tik", "twitch", "twitcha", "twitchu"];
const SITES: &[&str] = &[
    "spotif", "netflix", "netfliks", "tidal", "disney", "soundcloud", "polsat", "facebook", "fejsbuk", "tiktok", "instagram", "dysk", "pulpit",
    "pobran", "plik", "folder",
];
/// „Puść wiadomość”, „włącz ustawienia muzyki”, „zagraj ze mną”: to nie to.
const OTHER: &[&str] = &[
    "wiadomosc", "mail", "sms", "przelew", "skrypt", "komend", "test", "program", "aplikacj", "okno", "zdjec", "ustawien", "glosnos", "glosniej",
    "ciszej", "widget", "widzet", "odtwarzacz", "powiadomien", "dzwiek", "tryb", "swiat", "druk", "napisy", "pelny", "pelen", "ekran", "autoodtw", "jakosc",
    "komentarz", "lektor", "kopi", "prezentac", "poczt", "nagranie", "psa",
];
const BROWSERS: &[(&str, &str)] =
    &[("brave", "Brave"), ("chrom", "Chrome"), ("edge", "Edge"), ("firefo", "Firefox"), ("vivald", "Vivaldi")];
/// Najdłuższe zapytanie; więcej słów to opowieść, a nie tytuł.
const LONGEST: usize = 14;

/// Co z wypowiedzi `text` Dockyard ma zrobić sam. `refusal` to odpowiedź pomocnika, który niczego nie próbował.
/// Zadanie to argumenty narzędzia `dockyard`.
pub fn claim(text: &str, refusal: Option<&str>) -> Option<Claim> {
    let words = words(text);
    match refusal {
        None => control(&words).map(|task| Claim { task: task.to_string(), rest: None }).or_else(|| asked(&words)),
        Some(answer) => refused(&words, answer),
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Word {
    /// Tak, jak padło, ale bez cudzysłowów i przecinków.
    shown: String,
    /// Małymi literami i bez polskich znaków.
    plain: String,
    /// Po tym słowie jest przecinek albo koniec zdania.
    pause: bool,
}

impl Word {
    fn is(&self, list: &[&str]) -> bool {
        list.contains(&self.plain.as_str())
    }

    fn like(&self, list: &[&str]) -> bool {
        list.iter().any(|start| self.plain.starts_with(start))
    }

    /// Czy od takiego słowa zaczyna się polecenie.
    fn orders(&self) -> bool {
        self.like(ORDER) || self.is(START) || self.is(PLAY) || self.is(STOP)
    }

    fn elsewhere(&self) -> bool {
        self.is(PLACES) || self.like(SITES)
    }

    fn empty(&self) -> bool {
        self.is(FILLER) || self.is(JOIN) || self.is(WISH)
    }

    fn youtube(&self) -> bool {
        self.plain == "yt" || self.like(&["youtub", "jutub", "jutjub", "jutiub"])
    }
}

fn words(text: &str) -> Vec<Word> {
    let mut words: Vec<Word> = vec![];
    for part in text.split_whitespace() {
        let shown = part.trim_matches(|c: char| !c.is_alphanumeric());
        let pause = part.ends_with([',', '.', '?', '!', ';', ':']);
        if shown.is_empty() {
            words.iter_mut().last().into_iter().for_each(|word| word.pause |= pause);
            continue;
        }
        words.push(Word { shown: shown.into(), plain: shown.to_lowercase().chars().map(fold).collect(), pause });
    }
    // „You Tube” to jedno słowo.
    while let Some(at) = words.windows(2).position(|pair| pair[0].plain == "you" && pair[1].plain.starts_with("tub")) {
        let tube = words.remove(at + 1);
        words[at] = Word { shown: "YouTube".into(), plain: "youtube".into(), pause: tube.pause };
    }
    words
}

fn fold(c: char) -> char {
    match c {
        'ą' => 'a',
        'ć' => 'c',
        'ę' => 'e',
        'ł' => 'l',
        'ń' => 'n',
        'ó' => 'o',
        'ś' => 's',
        'ź' | 'ż' => 'z',
        c => c,
    }
}

fn join(words: &[Word]) -> String {
    words.iter().map(|word| word.shown.as_str()).collect::<Vec<_>>().join(" ")
}

fn press(what: &str) -> Value {
    json!({ "do": "music", "what": what })
}

/// Krótkie polecenia dla tego, co już gra: „zatrzymaj muzykę”, „następna piosenka”.
fn control(words: &[Word]) -> Option<Value> {
    let (words, _) = bare(words);
    let heart: Vec<&Word> = words.iter().filter(|word| !word.is(FILLER) && !word.is(&["na", "dalej"])).collect();
    let (last, first) = heart.split_last()?;
    let named = last.like(SOUND) || last.is(&["numer"]);
    let turn = |word: &Word| match word {
        word if word.like(&["nastepn", "kolejn"]) => Some("next"),
        word if word.like(&["poprzedni"]) => Some("previous"),
        _ => None,
    };
    let what = match first {
        [verb] if named && verb.is(STOP) => "pause",
        [verb] if named && (verb.is(PLAY) || verb.is(START) || verb.is(&["wznow"])) => "play",
        [which] if named => turn(which)?,
        [verb, which] if named && (verb.is(PLAY) || verb.is(START) || verb.is(&["przelacz", "daj"])) => turn(which)?,
        [verb] if verb.is(PLAY) || verb.is(START) => turn(last)?,
        [] if last.is(&["pusc", "graj"]) && words.iter().any(|word| word.is(&["dalej"])) => "play",
        _ => return None,
    };
    // „Puść tę piosenkę” wskazuje coś, co widać, a my tego nie wiemy.
    let pointed = what == "play" && words.iter().any(|word| word.is(&["ten", "ta", "te", "to", "tego"]));
    (!pointed).then(|| press(what))
}

/// „Puść Queen na YouTube”, także razem z innym poleceniem.
fn asked(words: &[Word]) -> Option<Claim> {
    (0..words.len()).find_map(|at| {
        let verb = &words[at];
        let strong = verb.is(PLAY);
        let near = &words[at.saturating_sub(3)..at];
        let refused = near.iter().rposition(|word| word.is(&["nie"])).is_some_and(|no| near[no + 1..].iter().all(Word::empty));
        // „Otwórz Play Station”, „chcę odtworzyć…”: bezokolicznik musi mieć przed sobą prośbę.
        let infinitive = verb.plain.ends_with('c') && !verb.is(&["pusc", "zapusc"]);
        if !(strong || verb.is(START)) || refused || infinitive && !near.iter().any(|word| word.is(WISH)) {
            return None;
        }
        let end = (at + 1..words.len()).find(|&next| begins(words, next)).unwrap_or(words.len());
        let told = &words[at + 1..end];
        let told = &told[..told.iter().rposition(|word| !word.is(JOIN)).map_or(0, |last| last + 1)];
        // „Otwórz YouTube Music i włącz mi tam coś do sprzątania”.
        let there = told.iter().any(|word| word.is(&["tam"])) && words[..at].iter().any(Word::youtube);
        let (mut task, with) = match query(told, strong || there) {
            Some((query, with)) => (find(&query, with), with),
            None if at > 0 || end < words.len() => (control(&words[at..end])?, None),
            None => return None,
        };
        let (rest, browser) = around(&words[..at], &words[end..])?;
        if let (None, Some(browser), false) = (with, browser, task["query"].is_null()) {
            task["with"] = browser.into();
        }
        Some(Claim { task: task.to_string(), rest })
    })
}

/// Co zostaje dla pomocnika z reszty wypowiedzi i w jakiej przeglądarce ma zagrać; `None`, gdy przez tę resztę
/// nie jest to prośba, żeby coś puścić teraz. Niczego nie gubimy po cichu.
fn around(before: &[Word], after: &[Word]) -> Option<(Option<String>, Option<&'static str>)> {
    let (mut rest, mut with) = (vec![], None);
    for (part, first) in [(before, true), (after, false)] {
        let Some(from) = part.iter().position(|word| !word.empty()) else { continue };
        let to = part.iter().rposition(|word| !word.empty()).map_or(from, |last| last + 1);
        let whole = &part[from..to];
        let clock = part.windows(2).any(|pair| pair[0].is(&["o", "za", "po"]) && !pair[0].pause && !pair[1].empty());
        let timed = clock && !whole.iter().any(Word::orders);
        if first && (whole.iter().any(|word| word.is(LATER) || word.like(QUOTE)) || timed) {
            return None;
        }
        match place(whole) {
            Some(browser) => with = with.or(browser),
            // „Mam prośbę, puść…”, „Ada, puść…”.
            None if whole.len() < 3 && !whole.iter().any(|word| word.orders() || word.is(ASK)) => {}
            None => rest.push(join(whole)),
        }
    }
    Some(((!rest.is_empty()).then(|| rest.join(", ")), with))
}

/// Czy od tego słowa zaczyna się następne polecenie.
fn begins(words: &[Word], at: usize) -> bool {
    (words[at - 1].pause || words[at - 1].is(JOIN)) && words[at].orders()
}

/// „Otwórz Brave”, „włącz YouTube Music”: samo miejsce, w którym ma zagrać.
fn place(words: &[Word]) -> Option<Option<&'static str>> {
    let (verb, named) = words.split_first()?;
    let mut with = None;
    let only = named.iter().all(|word| {
        let browser = browser(word);
        with = with.or(browser);
        browser.is_some() || word.youtube() || word.is(LINK) || word.empty() || word.like(&["music", "przegladark"])
    });
    (only && !named.is_empty() && (verb.is(&["otworz"]) || verb.is(START))).then_some(with)
}

fn browser(word: &Word) -> Option<&'static str> {
    BROWSERS.iter().find(|(start, _)| word.plain.starts_with(start)).map(|(_, name)| *name)
}

fn find(query: &str, with: Option<&str>) -> Value {
    let mut task = json!({ "do": "music", "what": "play", "query": query });
    if let Some(with) = with {
        task["with"] = with.into();
    }
    task
}

/// Czego szukać i w jakiej przeglądarce; `None`, gdy to nie prośba o coś z YouTube.
fn query(words: &[Word], strong: bool) -> Option<(String, Option<&'static str>)> {
    let first = words.iter().find(|word| !word.is(FILLER))?;
    if words.iter().any(|word| word.elsewhere() || word.is(&["mna", "toba"])) || first.like(OTHER) {
        return None;
    }
    // „Puść ten film, który…”, „puść mu wiadomość”: to trzeba najpierw zrozumieć.
    if first.is(&["mu", "jej", "im"]) || words.iter().any(|word| word.is(&["ktory", "ktora", "ktore", "ktorego"])) {
        return None;
    }
    // „Zagraj w Metina”.
    if first.is(&["w", "we"]) && !words.iter().any(Word::youtube) {
        return None;
    }
    let marked = words.iter().any(|word| word.youtube() || word.like(SOUND));
    if !strong && (!marked || words.iter().any(|word| word.like(OTHER))) {
        return None;
    }
    // „…jutro”, „…za dziesięć minut”.
    let last = words.last()?;
    if last.is(LATER) || last.like(&["minut", "godzin"]) && words.iter().any(|word| word.is(&["za"])) {
        return None;
    }
    // „…i odpisz Kasi, że będę o piątej”: nieznany ciąg dalszy, a nie tytuł. Nazwiska są dużą literą.
    let more = |at: usize| words[at].is(JOIN) && words.len() - at > 3 && words[at + 1].shown.starts_with(char::is_lowercase);
    if (1..words.len().saturating_sub(1)).any(more) {
        return None;
    }
    let (left, with) = bare(words);
    sensible(&left).then(|| {
        let kind = if left[0].is(&["do", "na", "dla"]) { "muzyka " } else { "" };
        (format!("{kind}{}", join(&left)), with)
    })
}

/// Czy da się tego szukać, czy to tylko „ten pierwszy film” albo „jeszcze raz”.
fn sensible(words: &[Word]) -> bool {
    words.len() <= LONGEST && words.iter().any(|word| !(word.is(KIND) || word.is(LINK) || word.is(VAGUE) || word.is(FILLER) || word.like(WHICH)))
}

/// Same słowa do szukania: bez miejsca, uprzejmości i nazwy rodzajowej.
fn bare(words: &[Word]) -> (Vec<Word>, Option<&'static str>) {
    let (mut left, mut with): (Vec<Word>, _) = (vec![], None);
    let mut at = 0;
    while at < words.len() {
        let word = &words[at];
        let linked = left.last().is_some_and(|word| word.is(LINK));
        let named = browser(word).filter(|_| linked || left.last().is_some_and(|word| word.like(&["przegladar"])));
        if word.is(&["przyklad"]) && linked {
            left.pop(); // „na przykład”
        } else if word.youtube() || named.is_some() {
            with = with.or(named);
            while left.last().is_some_and(|word| word.is(LINK) || word.like(&["przegladar"])) {
                left.pop();
            }
            at += usize::from(word.youtube() && words.get(at + 1).is_some_and(|next| next.is(&["music", "musicu"])));
        } else {
            left.push(word.clone());
        }
        at += 1;
    }
    trim(&mut left);
    // „Piosenkę Abby”, ale „piosenkę z Titanica” i „film o kotach” bez pierwszego słowa straciłyby sens.
    while left.len() > 1 && left[0].is(KIND) && !left[1].is(LINK) && !left[1].is(&["o", "dla", "od"]) {
        left.remove(0);
        trim(&mut left);
    }
    (left, with)
}

fn trim(words: &mut Vec<Word>) {
    let from = words.iter().position(|word| !word.is(FILLER)).unwrap_or(words.len());
    words.drain(..from);
    let to = words.iter().rposition(|word| !word.is(FILLER)).map_or(0, |last| last + 1);
    words.truncate(to);
}

/// Pomocnik odmówił albo oddał nam słowa do szukania w umówiony sposób: `PLAY: …`.
fn refused(asked: &[Word], answer: &str) -> Option<Claim> {
    let given = answer.lines().find_map(|line| line.trim().strip_prefix(codex::PLAY)).map(str::trim).filter(|text| !text.is_empty());
    let verb = asked.iter().position(|word| word.is(PLAY) || word.is(START));
    if given.is_none() {
        let plain: String = answer.to_lowercase().chars().map(fold).collect();
        let has = |list: &[&str]| list.iter().any(|part| plain.contains(part));
        let no = has(&["nie moge", "nie jestem w stanie", "nie potrafie", "nie mam mozliwosci", "tylko z plikow", "wtyczk"]);
        let music = has(&["muzy", "utwor", "piosen", "odtworz", "odtwarza", "nagran", "chronion", "youtube", "sound"]);
        // Zgadujemy tylko, gdy człowiek na pewno chciał coś puścić, a nie np. zamknąć YouTube.
        let other = asked.iter().any(|word| word.like(ORDER) || word.is(STOP) || word.is(&["nie"]) || word.elsewhere() || word.is(ASK));
        if !(no && music) || other || verb.is_none() && asked.len() > 6 {
            return None;
        }
    }
    let at = verb.map_or(0, |at| at + 1);
    let end = (at.max(1)..asked.len()).find(|&next| begins(asked, next)).unwrap_or(asked.len());
    let (own, with) = bare(&asked[at..end]);
    let own = Some(own).filter(|own| sensible(own) && !own[0].like(OTHER)).map(|own| join(&own));
    // Model potrafi dopisać do zapytania własne ograniczenia, których nikt nie chciał.
    let given = given.map(|text| (text, text.to_lowercase().contains("publiczn") || text.contains("1931")));
    let task = match (given, own) {
        (Some((text, false)), _) => find(text, with),
        (_, Some(own)) => find(&own, with),
        (Some(_), None) => press("play"),
        (None, None) => return None,
    };
    let rest = verb.and_then(|verb| around(&asked[..verb], &asked[end..])).and_then(|(rest, _)| rest);
    Some(Claim { task: task.to_string(), rest })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(text: &str) -> Option<(String, Option<String>)> {
        claim(text, None).map(|claim| (claim.task, claim.rest))
    }

    fn song(query: &str) -> Option<(String, Option<String>)> {
        Some((find(query, None).to_string(), None))
    }

    #[test]
    fn songs_and_videos_are_ours() {
        for (text, query) in [
            ("Puść mi Queen, Bohemian Rhapsody, na YouTube.", "Queen Bohemian Rhapsody"),
            ("Puść mi Queen „Bohemian Rhapsody” na YouTube.", "Queen Bohemian Rhapsody"),
            ("Uruchom mi ten utwór z YouTube'a, Skolim wygląda idealnie.", "Skolim wygląda idealnie"),
            ("no dobra, to włącz jakąś piosenkę Abby", "Abby"),
            ("Możesz mi puścić Dawida Podsiadłę?", "Dawida Podsiadłę"),
            ("odpal na jutubie nowy odcinek kanału zero", "nowy odcinek kanału zero"),
            ("Zagraj coś spokojnego, proszę.", "spokojnego"),
            ("puść piosenkę z Titanica", "piosenkę z Titanica"),
            ("Puść film o kotach", "film o kotach"),
            ("Włącz muzykę do sprzątania", "muzykę do sprzątania"),
            ("puść na You Tube Music Metallicę", "Metallicę"),
            ("Chciałbym posłuchać Chopina", "Chopina"),
            ("otwórz YouTube Music i włącz mi tam coś do sprzątania", "muzyka do sprzątania"),
            ("Puść coś do nauki", "muzyka do nauki"),
            ("Puść Upiór w operze", "Upiór w operze"),
            ("Puść Radiohead", "Radiohead"),
            ("Włącz jakąś muzykę Abby, na przykład Dancing Queen.", "Abby Dancing Queen"),
            ("Puść Perfect, Nie płacz Ewka", "Perfect Nie płacz Ewka"),
            ("Ada, puść Abbę", "Abbę"),
            ("Dobra, mam prośbę, puść Abbę", "Abbę"),
                    ] {
            assert_eq!(task(text), song(query), "{text}");
        }
    }

    #[test]
    fn everything_else_stays_with_the_helper() {
        for text in [
            "", "Włącz Discorda.", "Otwórz YouTube.", "Włącz YouTube Music", "Uruchom kalkulator.", "Włącz Netflixa i puść Wiedźmina na Netflixie",
            "Zagraj ze mną w szachy", "Zagraj w Metina", "Puść wiadomość do Kasi", "Włącz ustawienia muzyki", "Nie puszczaj tego",
            "Znajdź na jutubie film o naprawie roweru, ale nie puszczaj", "Puść Queen ze Spotify", "Włącz radio", "Puść film z pulpitu",
            "Co by tu puścić", "Puść to", "Puść ten film", "Puść tę piosenkę", "A przedtem uruchamiałaś, a teraz nie umiesz mi uruchomić.",
            "Jutro puść Queen", "O siódmej puść Queen", "Jak skończy się film, puść Queen", "Puść Queen za dziesięć minut", "Puść to jeszcze raz",
            "Puść od początku", "Odtwórz kopię zapasową", "Chcę odtworzyć usunięte zdjęcia", "Odtwórz prezentację", "Wrzuć mój film na YouTube",
            "Napisz do Kasi wiadomość: puść psa na spacer", "Znajdź na YouTube Queen i puść pierwszy film", "Włącz napisy na YouTube",
            "Puść mi ten film, który oglądałem wczoraj", "puść mu wiadomość", "Włącz pełny ekran na YouTube", "Uruchom YouTube i zaloguj się", "Otwórz Play Station Store", "Mówiłem puść Queen i nie zadziałało",
            "Puść Abbę i zanieś Kasi że będę o piątej", "Włącz Wi-Fi", "Jaka to piosenka?", "Czemu nie puściłaś muzyki", "Zatrzymaj film", "Wyłącz komputer", "Włącz tryb ciemny",
        ] {
            assert_eq!(task(text), None, "{text}");
        }
    }

    #[test]
    fn what_already_plays_is_only_pressed() {
        for (text, what) in [
            ("Zatrzymaj muzykę.", "pause"),
            ("Wyłącz już tę muzykę", "pause"),
            ("Puść muzykę", "play"),
            ("Włącz mi jakąś muzykę z YouTube'a", "play"),
            ("Następna piosenka!", "next"),
            ("włącz następny utwór", "next"),
            ("Puść kolejną", "next"),
            ("przełącz na poprzedni kawałek", "previous"),
            ("Puść dalej", "play"),
            ("Graj dalej!", "play"),
        ] {
            assert_eq!(task(text), Some((press(what).to_string(), None)), "{text}");
        }
    }

    #[test]
    fn the_rest_of_the_request_is_kept() {
        let both = |query: &str, with: Option<&str>, rest: Option<&str>| Some((find(query, with).to_string(), rest.map(str::to_owned)));
        assert_eq!(task("Otwórz Notatnik i puść Abbę."), both("Abbę", None, Some("Otwórz Notatnik")));
        assert_eq!(task("Puść Kasię i Tomka, a potem zminimalizuj okno."), both("Kasię i Tomka", None, Some("zminimalizuj okno")));
        assert_eq!(task("Jaka jest pogoda? I puść Abbę"), both("Abbę", None, Some("Jaka jest pogoda")));
        for (text, rest) in [
            ("Odczytaj mi maile i puść Abbę", "Odczytaj mi maile"),
            ("Zadzwoń do mamy i puść Abbę", "Zadzwoń do mamy"),
            ("Wejdź na Facebooka i puść Abbę", "Wejdź na Facebooka"),
            ("Daj głośniej i puść Abbę", "Daj głośniej"),
            ("Puść Abbę i odpisz Kasi że będę o piątej", "odpisz Kasi że będę o piątej"),
            ("Czy możesz puścić Abbę i otworzyć Notatnik", "otworzyć Notatnik"),
            ("Wyjdź i puść Abbę", "Wyjdź"),
        ] {
            assert_eq!(task(text), both("Abbę", None, Some(rest)), "{text}");
        }
        assert_eq!(task("Otwórz Notatnik i puść muzykę"), Some((press("play").to_string(), Some("Otwórz Notatnik".into()))));
        assert_eq!(task("Zatrzymaj muzykę i otwórz Notatnik"), None, "to zrobi pomocnik");
        assert_eq!(task("Otwórz Brave i puść Abbę na YouTube"), both("Abbę", Some("Brave"), None));
        assert_eq!(task("puść Abbę w Chromie"), both("Abbę", Some("Chrome"), None));
        assert_eq!(task("puść Abbę w przeglądarce Brave"), both("Abbę", Some("Brave"), None));
    }

    #[test]
    fn refusal_is_turned_into_playing() {
        let after = |text: &str, answer: &str| claim(text, Some(answer)).map(|claim| claim.task);
        let abba = Some(find("Abba", None).to_string());
        assert_eq!(after("a teraz może Abba", "Nie mogę odtworzyć muzyki ABBY bez dostępu do biblioteki."), abba);
        assert_eq!(after("a teraz może Aba", "PLAY: Abba"), abba);
        assert_eq!(after("włącz coś", "PLAY: nagrania sprzed 1931 roku"), Some(press("play").to_string()));
        let cleaning = "otwórz YouTube Music i włącz mi tam coś do sprzątania";
        assert_eq!(after(cleaning, "PLAY: muzyka do sprzątania"), Some(find("muzyka do sprzątania", None).to_string()));
        let both = claim("otwórz Notatnik i zapuść tam jakieś rytmy", Some("PLAY: rytmy")).unwrap();
        assert_eq!((both.task, both.rest), (find("rytmy", None).to_string(), Some("otwórz Notatnik".into())));
        for (text, answer) in [
            ("Zamknij YouTube", "Nie mogę zamknąć YouTube."),
            ("Zatrzymaj film", "Nie mogę zatrzymać filmu na YouTube."),
            ("Ścisz muzykę", "Nie mogę ściszyć muzyki."),
            ("Wyślij Kasi link do tego filmu", "Nie mogę wysłać linku do YouTube."),
            ("Nie puszczaj muzyki", "Nie mogę zatrzymać muzyki."),
            ("Włącz napisy", "Nie mogę włączyć napisów na YouTube."),
            ("która godzina", "Jest ósma."),
            ("wyślij maila", "Nie mogę wysłać maila."), ("puść Queen ze Spotify", "Nie mogę odtworzyć muzyki."),
        ] {
            assert_eq!(after(text, answer), None, "{text}");
        }
    }
}
