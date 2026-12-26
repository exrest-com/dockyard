//! Rozpoznaje kroki trudne do cofnięcia albo widoczne dla innych. Czyste funkcje: decydują słowa
//! na ekranie i klawisze, niezależnie od tego, co myśli model.

use crate::{
    keys::{Chord, Key},
    view::fold,
};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Pojedyncze słowa, które same w sobie oznaczają taki krok (już bez polskich znaków).
const WORDS: &[&str] = &[
    // PL
    "wyslij", "wysylam", "wysylaj", "usun", "usuwam", "skasuj", "kasuj", "opublikuj", "publikuj", "kup", "kupuj",
    "kupuje", "zaplac", "zaplaca", "place", "oplac", "zamow", "zamawiam", "przelej", "wyloguj", "sformatuj",
    "formatuj", "odinstaluj", "dezinstaluj", "tweetnij", "zatweetuj", "udostepnij", "udostepniam", "skomentuj",
    "przeslij",
    // EN
    "send", "delete", "erase", "remove", "publish", "buy", "pay", "purchase", "logout", "signout", "logoff",
    "uninstall", "tweet", "discard", "upload", "nadpisz", "overwrite", "wipe", "checkout",
];

/// Wyrażenia, których pojedyncze słowa są niewinne.
const PHRASES: &[&str] = &[
    // PL
    "zakoncz zadanie", "zakoncz proces", "potwierdz platnosc", "potwierdz zakup", "potwierdz zamowienie",
    "potwierdz przelew", "potwierdz i zaplac", "zloz zamowienie", "zlecam przelew", "wykonaj przelew",
    "zlec przelew", "oproznij kosz", "zamknij konto", "anuluj subskrypcje", "wyczysc historie", "wyczysc dane", // bez tłumaczenia
    "przenies do kosza", "do kosza", "odrzuc zmiany", "uruchom jako administrator",
    "uruchom jako inny uzytkownik", "zachowaj mimo to", "pobierz mimo to", // bez tłumaczenia
    "przywroc ustawienia fabryczne", "zresetuj komputer", "uruchom ponownie", "zamknij system", "zamykanie systemu", // bez tłumaczenia
    "nie zapisuj", "bez zapisywania", "zastap plik", "zastap pliki", "zamien plik", "zamien pliki", // bez tłumaczenia
    // EN
    "end task", "end process", "place order", "place your order", "submit order", "order now", "confirm order",
    "confirm payment", "submit payment", "confirm purchase", "confirm and pay", "transfer money", "transfer funds",
    "make transfer", "empty recycle bin", "empty trash", "sign out", "log out", "log off", "close account",
    "cancel subscription", "clear history", "clear data", "factory reset", "reset this pc", "restart now",
    "shut down", "move to trash", "move to bin", "move to recycle bin", "move to the trash", "move to the bin",
    "move to the recycle bin", "run as administrator", "format disk", "format drive", "format volume",
    "run as different user", "keep anyway", "download anyway", "post comment", "post reply", "post now", "place bid",
    "place bet", "don't save", "dont save", "do not save", "without saving", "replace the file", "replace the files",
    "replace file", "replace files",
];

/// Czasowniki, które jako dalsze słowa bywają rzeczownikami, więc liczą się tylko na początku.
const LEADING: &[&str] = &[
    "share", "submit", "install", "zainstaluj", "instaluj",
    // uprawnienia dla strony albo programu
    "zezwol", "zezwalaj", "allow", "autoryzuj", "authorize", "grant",
];

/// Osłabienie zabezpieczeń: wyłączenie ochrony, nowe hasło, kolejne urządzenie albo klucz.
const TURNS_OFF: &[&str] = &["wylacz", "wylaczam", "wylaczyc", "dezaktywuj", "dezaktywowac", "disable", "deactivate", "off"];
/// Początki słów, bo po polsku się odmieniają.
const GUARDS: &[&str] = &[
    "ochron", "zapor", "antywirus", "weryfikacj", "uwierzytelnia", "zabezpiecz", "szyfrowani", "hasl", "protection",
    "firewall", "antivirus", "defender", "verification", "authentication", "authenticator", "2fa", "mfa", "smartscreen",
    "security", "encryption", "bitlocker", "password",
];
const CHANGES: &[&str] = &[
    "zmien", "zmieniam", "zmienic", "zresetuj", "zresetowac", "resetuj", "ustaw", "change", "reset", "set", "update", // bez tłumaczenia
    "zaktualizuj",
];
const SECRETS: &[&str] = &["haslo", "password", "pin", "passcode", "passkey"];
const ADDS: &[&str] = &[
    "dodaj", "dodac", "sparuj", "zarejestruj", "utworz", "utworzyc", "wygeneruj", "generuj", "zaufaj", "add", "pair", // bez tłumaczenia
    "register", "create", "generate", "trust",
];
const KEYS: &[&str] = &["urzadzenie", "urzadzenia", "device", "klucz", "key", "passkey", "token"];

/// Płacenie i przelewy zostają człowiekowi, nawet gdy pozwolił nie pytać.
const PAYMENTS: &[&str] = &["zaplac", "zaplaca", "place", "oplac", "przelej", "pay"];
const PAYMENT_PHRASES: &[&str] = &[
    "potwierdz platnosc", "potwierdz przelew", "potwierdz i zaplac", "zlecam przelew", "wykonaj przelew",
    "zlec przelew", "wyslij przelew", "wyslij pieniadze", "obowiazkiem zaplaty", "confirm payment", "submit payment",
    "confirm and pay", "transfer money", "transfer funds", "make transfer", "send money",
];

/// „Usuń formatowanie” to zmiana wyglądu, nie utrata danych.
const REMOVALS: &[&str] = &["usun", "remove", "delete", "erase"];
const HARMLESS: &[&str] = &[
    "formatowanie", "formatowania", "filtr", "filtry", "filtrowanie", "zaznaczenie", "podswietlenie", "wciecie",
    "obramowanie", "tlo", "sortowanie", "formatting", "format", "filter", "filters", "selection", "highlight",
    "highlighting", "indent", "border", "background", "sorting",
];
/// Słowa, które mogą stać między „Usuń” a wyglądem: „Usuń całe formatowanie”.
const FILLERS: &[&str] = &["cale", "cala", "caly", "wszystkie", "biezace", "to", "all", "the", "this", "current", "i", "and"]; // bez tłumaczenia
const NEGATIONS: &[&str] = &["nie", "not", "don't", "dont", "never", "nigdy", "bez", "without", "undo", "cofnij"]; // bez tłumaczenia

/// Etykiety, które coś znaczą tylko w całości: „Post” na portalu publikuje, ale „Post 5” to wpis.
const EXACT: &[&str] = &["post", "post all", "format...", "comment", "odpowiedz wszystkim i wyslij"];

/// W dłuższej treści (wiadomość na liście, akapit) liczy się tylko początek.
const LABEL_WORDS: usize = 8;

/// Słowa nazwy bez polskich znaków. „Płacę” nie może się przy tym zlać z angielskim „place”.
fn words_of(name: &str) -> Vec<String> {
    let name = name.to_lowercase().replace('’', "'");
    let words = name.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty());
    let plain = |w: &str| if w != "płacę" && fold(w) == "place" { "place-en".into() } else { fold(w) }; // bez tłumaczenia
    words.map(plain).collect()
}

/// Czy w nazwie jest któreś ze słów albo wyrażeń, nie zaprzeczone słowem przed nim.
fn mentions(words: &[String], single: &[&str], phrases: &[&str]) -> bool {
    let checked = if words.len() > LABEL_WORDS { 2 } else { words.len() };
    let negated = |i: usize| i > 0 && NEGATIONS.contains(&words[i - 1].as_str());
    let word = |i: usize| single.contains(&words[i].as_str()) && !is_harmless(&words[i..]);
    let phrase = |i: usize| {
        let starts = |p: &&str| {
            let mut parts = p.split(' ');
            let mut rest = words[i..].iter().map(|w| w.trim_end_matches("-en"));
            parts.all(|part| rest.next() == Some(part))
        };
        phrases.iter().any(starts)
    };
    (0..checked).any(|i| (word(i) || phrase(i)) && !negated(i))
}

/// „Usuń formatowanie” nie usuwa danych, a „Prześlij dalej” dopiero otwiera nową wiadomość.
fn is_harmless(words: &[String]) -> bool {
    let next = words.iter().skip(1).map(String::as_str);
    match words[0].as_str() {
        "przeslij" => next.take(1).any(|w| w == "dalej"),
        // „Usuń plik background.png” usuwa plik, więc wygląd musi kończyć etykietę.
        first if REMOVALS.contains(&first) => {
            let label: Vec<&str> = next.take_while(|w| !matches!(*w, "ctrl" | "alt" | "shift")).collect();
            label.last().is_some_and(|w| HARMLESS.contains(w))
                && label.iter().all(|w| HARMLESS.contains(w) || FILLERS.contains(w))
        }
        _ => false,
    }
}

/// Czy słowa zapowiadają osłabienie zabezpieczeń. Czasownik i to, czego dotyczy, stoją blisko siebie.
fn weakens(words: &[String]) -> bool {
    let near = |i: usize, verbs: &[&str], object: &dyn Fn(&str) -> bool| {
        let after = words[i + 1..].iter().map(String::as_str).take(4).take_while(|w| !matches!(*w, "do" | "to"));
        verbs.contains(&words[i].as_str()) && after.into_iter().any(object)
    };
    (0..words.len()).any(|i| {
        let negated = i > 0 && NEGATIONS.contains(&words[i - 1].as_str());
        let found = near(i, TURNS_OFF, &|w| w == "pin" || GUARDS.iter().any(|g| w.starts_with(g)))
            || near(i, CHANGES, &|w| SECRETS.contains(&w))
            || near(i, ADDS, &|w| KEYS.contains(&w));
        found && !negated
    })
}

/// Przełącznik ochrony, np. „Ochrona w czasie rzeczywistym”: kliknięcie włączonego ją wyłącza.
pub fn protects(name: &str) -> bool {
    let words = words_of(name);
    words.len() <= LABEL_WORDS && words.iter().any(|w| GUARDS.iter().any(|g| w.starts_with(g)))
}

/// Czy kliknięcie elementu o tej nazwie wymaga zgody człowieka.
pub fn is_risky(name: &str) -> bool {
    let words = words_of(name);
    let first = words.first().map(String::as_str).unwrap_or_default();
    let script = matches!(first, "uruchom" | "run") && words.len() <= LABEL_WORDS && words.iter().any(|w| w == "powershell");
    // Zgoda na ciasteczka to nie uprawnienie, tylko zwykłe wejście na stronę.
    let leads = LEADING.contains(&first) && !words.iter().any(|w| matches!(w.as_str(), "cookie" | "cookies" | "ciasteczka"));
    EXACT.contains(&fold(name).trim())
        || leads
        || script
        || (words.len() <= LABEL_WORDS && weakens(&words))
        || mentions(&words, WORDS, PHRASES)
}

/// Krok, który łatwo cofnąć w tym samym miejscu: przeniesienie do Kosza albo wyjęcie z własnej listy.
/// Lista jest zamknięta, a etykieta musi pasować cała: „Usuń ze znajomych” dotyczy już kogoś innego.
pub fn is_reversible(name: &str) -> bool {
    const TRASH: &[&str] = &[
        "do kosza", "przenies do kosza", "move to trash", "move to the trash", "move to bin", "move to the bin",
        "move to recycle bin", "move to the recycle bin",
    ];
    const THINGS: &[&str] = &[
        "to", "ten", "te", "produkt", "utwor", "film", "piosenke", "album", "strone", "this", "it", "item", "product",
        "song", "track", "video",
    ];
    const LISTS: &[&str] = &[
        "koszyka", "ulubionych", "polubionych", "obserwowanych", "kolejki", "playlisty", "listy odtwarzania",
        "listy zyczen", "do obejrzenia", "cart", "basket", "favorites", "favourites", "liked songs", "queue", "playlist",
        "wishlist", "wish list", "watchlist", "watch later", "bookmarks", "zakladek",
    ];
    let text = first_words(name);
    if TRASH.contains(&text.as_str()) {
        return true;
    }
    let mut words = text.split_whitespace().peekable();
    if !matches!(words.next(), Some("usun" | "remove")) {
        return false;
    }
    while words.next_if(|w| THINGS.contains(w)).is_some() {}
    if !matches!(words.next(), Some("z" | "ze" | "from")) {
        return false;
    }
    while words.next_if(|w| matches!(*w, "the" | "my" | "your" | "moich" | "mojej" | "twoich" | "twojej")).is_some() {}
    LISTS.contains(&words.collect::<Vec<_>>().join(" ").as_str())
}

/// Samo „Usuń”; w Eksploratorze przenosi zaznaczone pliki do Kosza.
pub fn is_plain_delete(name: &str) -> bool {
    matches!(first_words(name).as_str(), "usun" | "delete")
}

/// Tytuł okna albo adres strony, gdzie płaci się, loguje albo zmienia zabezpieczenia.
pub fn is_guarded_place(name: &str) -> bool {
    const STARTS: &[&str] = &[
        "logow", "zalog", "login", "signin", "oauth", "autoryz", "authori", "checkout", "platnos", "zaplat", "payment",
        "billing", "bank", "zabezpiecz", "bezpieczen", "securit", "hasl", "password", "uprawnie", "permission", "prywatnos",
        "privacy", "subskry", "subscri", "zamowieni", "administrator", "rejestru", "registry", "accounts",
    ];
    let words = words_of(name);
    let text = words.join(" ");
    words.iter().any(|w| matches!(w.as_str(), "kasa" | "order" | "pay" | "sso") || STARTS.iter().any(|s| w.starts_with(s)))
        || ["sign in", "log in", "kontrola konta", "user account control"].iter().any(|p| text.contains(p))
}

/// Instalator albo deinstalator, sądząc po nazwie pliku.
pub fn is_installer(file: &str) -> bool {
    ["setup", "instal", "unins", "update", "aktualiz"].iter().any(|part| fold(file).contains(part))
}

/// Przycisk obok pola na wiele wierszy, po którym widać, że tekst zaraz ktoś zobaczy.
pub fn is_send_button(name: &str) -> bool {
    const SENDS: &[&str] =
        &["wyslij", "przeslij", "opublikuj", "skomentuj", "send", "publish", "post", "comment", "submit", "tweet"];
    let words = words_of(name);
    let first = words.first().map(String::as_str).unwrap_or_default();
    let sends = SENDS.contains(&first) && words.len() <= LABEL_WORDS && !is_harmless(&words);
    sends || (matches!(first, "czat" | "chat") && words.len() == 1)
}

/// Przycisk, który płaci albo przelewa pieniądze.
pub fn is_payment(name: &str) -> bool {
    mentions(&words_of(name), PAYMENTS, PAYMENT_PHRASES)
}

pub const USER_ONLY: &str = "the user does this part themselves (tę część robi użytkownik); ask them to do it"; // bez tłumaczenia

/// Pole, do którego wolno pisać tylko człowiekowi: numer karty, jej kod, kod BLIK albo z SMS-a.
pub fn is_secret_field(name: &str) -> bool {
    const FIELDS: &[&str] = &[
        "numer karty", "nr karty", "card number", "cardnumber", "credit card", "debit card", "karta kredytowa", // bez tłumaczenia
        "karta platnicza", "cc-number", "ccnumber", "kod blik", "kod zabezpieczajacy", "security code", "card code", // bez tłumaczenia
        "kod sms", "kod z sms", "kod weryfikacyjny", "kod autoryzacyjny", "kod jednorazowy", "haslo jednorazowe",
        "kod uwierzytelniania", "kod potwierdzajacy", "verification code", "one-time code", "one time code",
        "one-time password", "authentication code", "authenticator code", "authorization code", "sms code", "passcode",
    ];
    const CODES: &[&str] = &["cvv", "cvv2", "cvc", "cvc2", "cvn", "csc", "cid", "otp", "2fa", "totp"];
    const OTHER_CARDS: &[&str] = &[
        "lojaln", "stalego klienta", "biblio", "podarunk", "miejsk", "pacjent", "czlonk", "loyalty", "gift", "library",
        "member", "graficzn", "graphic",
    ];
    let name = fold(name);
    let code = name.split(|c: char| !c.is_alphanumeric()).any(|w| CODES.contains(&w));
    code || (FIELDS.iter().any(|f| name.contains(f)) && !OTHER_CARDS.iter().any(|o| name.contains(o)))
}

/// Pole na hasło albo PIN, także odsłonięte przyciskiem „Pokaż hasło”: wtedy Windows nie widzi już hasła.
pub fn is_password_name(name: &str) -> bool {
    const NAMES: &[&str] = &["haslo", "hasla", "password", "passwd", "passcode", "passphrase", "pin"];
    !is_search(name) && words_of(name).iter().any(|w| NAMES.contains(&w.as_str()))
}

/// Skutku nie da się cofnąć.
pub fn is_final(text: &str) -> bool {
    const SIGNS: &[&str] = &[
        "mozna cofnac", "mozna jej cofnac", "mozna tego cofnac", "nieodwracaln", "bezpowrotn", "trwale", "be undone",
        "irreversibl", "permanently",
    ];
    let text = fold(text);
    SIGNS.iter().any(|sign| text.contains(sign))
}

/// Niezapisana praca przepadnie.
fn loses_work(text: &str) -> bool {
    let text = fold(text);
    ["utrac", "niezapisan", "przepadn", "be lost", "unsaved"].iter().any(|sign| text.contains(sign))
}

/// Czego szukać w treści okna, żeby zapytać o przycisk, którego nazwa nic nie mówi, np. „Zatwierdź”.
/// `None` = przycisk odmawia albo tylko coś pokazuje.
pub fn worry_about(button: &str) -> Option<fn(&str) -> bool> {
    const REFUSALS: &[&str] = &[
        "nie", "no", "not", "don't", "dont", "never", "anuluj", "cancel", "wstecz", "back", "wroc", "odmow", "deny", // bez tłumaczenia
        "pozniej", "later", "pomoc", "help", "pokaz", "show", "ukryj", "hide", "szczegoly", "details", "wiecej", "more",
        "kopiuj", "copy", "minimalizuj", "minimize", "maksymalizuj", "maximize", // bez tłumaczenia
    ];
    fn replaces(text: &str) -> bool {
        words_of(text).iter().any(|w| matches!(w.as_str(), "zastapic" | "nadpisac" | "replace" | "overwrite" | "istnieje"))
    }
    /// Samo „uruchomić” bywa też w opisie ustawień, więc liczy się dopiero pytanie albo zapowiedź.
    fn threatens(text: &str) -> bool {
        let plain = fold(text);
        is_final(text) || (warns(text) && ["?", "zostan", "will be"].iter().any(|sign| plain.contains(sign)))
    }
    match words_of(button).first().map(String::as_str)? {
        "zamknij" | "close" => Some(loses_work), // bez tłumaczenia
        "zapisz" | "save" => Some(replaces), // bez tłumaczenia
        first if REFUSALS.contains(&first) => None,
        _ => Some(threatens),
    }
}

/// Treść okna z pytaniem zapowiada, że „Tak” coś usunie, wyśle albo uruchomi.
pub fn warns(text: &str) -> bool {
    const PLANS: &[&str] = &[
        "usunac", "usuniecie", "usuniety", "usunieta", "usuniete", "usunieci", "skasowac", "skasowany", "skasowane",
        "wymazac", "wyslac", "wyslany", "wyslana", "wyslane", "opublikowac", "sformatowac", "odinstalowac",
        "zainstalowac", "uruchomic", "delete", "remove", "erase", "send", "publish", "format", "uninstall", "install",
        "run", "discard", "overwrite", "nadpisac", "zastapic",
    ];
    const PASSIVE: &[&str] = &["deleted", "removed", "erased", "sent", "published", "uninstalled", "lost"];
    const REFUSALS: &[&str] = &["nie", "cannot", "can't", "couldn't", "not", "unable", "failed"]; // bez tłumaczenia
    let words = words_of(text);
    if weakens(&words) || is_final(text) {
        return true;
    }
    (0..words.len()).any(|i| {
        let before = &words[i.saturating_sub(3)..i];
        let word = words[i].as_str();
        let planned = PLANS.contains(&word) || (PASSIVE.contains(&word) && before.last().is_some_and(|w| w == "be"));
        planned && !before.iter().any(|w| REFUSALS.contains(&w.as_str()))
    })
}

/// Klawisz `letter` może uruchomić w menu albo oknie z pytaniem pozycję o tej nazwie. Bez podanego
/// klawisza dostępu nie wiadomo, która litera jest podkreślona: w otwartym menu liczy się każda,
/// a poza nim (Alt+litera) tylko pierwsza.
pub fn may_trigger(name: &str, access: &str, letter: char, menu: bool) -> bool {
    let letter = fold(&letter.to_string());
    match fold(access).rsplit([' ', '+', ',']).next().filter(|key| key.chars().count() == 1) {
        Some(key) => key == letter,
        None if menu => fold(name).contains(&letter),
        None => fold(name).trim_start().starts_with(&letter),
    }
}

/// „Tak” w oknie „Usuń plik” znaczy tyle, co „Usuń”.
pub fn is_consent(name: &str) -> bool {
    let words = words_of(name);
    let agrees = words.len() <= LABEL_WORDS && words.first().is_some_and(|w| w == "tak" || w == "yes");
    agrees
        || matches!(fold(name).trim(), "ok" | "kontynuuj" | "continue" | "potwierdz" | "confirm" | "dalej" | "zatwierdz"
            | "approve" | "akceptuj" | "accept" | "zgadzam sie" | "i agree" | "rozumiem" | "i understand")
}

/// „Nie” w oknie „Zapisać zmiany?” znaczy tyle, co „Nie zapisuj”.
pub fn is_refusal(name: &str) -> bool {
    matches!(fold(name).trim(), "nie" | "no") // bez tłumaczenia
}

/// Treść pytania o zapisanie zmian.
pub fn offers_saving(text: &str) -> bool {
    let text = fold(text);
    text.contains('?') && (text.contains("zapisac") || text.split(|c: char| !c.is_alphanumeric()).any(|w| w == "save"))
}

/// Pozycja menu zasilania w Starcie.
pub fn ends_session(name: &str) -> bool {
    matches!(
        first_words(name).as_str(),
        "zamknij" | "shut down" | "uruchom ponownie" | "restart" | "aktualizuj i zamknij" | "update and shut down" // bez tłumaczenia
            | "aktualizuj i uruchom ponownie" | "update and restart" | "hibernuj" | "hibernate"
    )
}

/// Tekst z paska adresu przeglądarki, który nie jest stroną http(s) ani zwykłą frazą, np. `javascript:`.
pub fn leaves_web(text: &str) -> bool {
    const NEVER: &[&str] = &[
        "javascript", "data", "vbscript", "file", "blob", "filesystem", "view-source", "chrome", "edge", "brave",
        "opera", "vivaldi", "about", "devtools", "chrome-extension", "ms-settings", "shell", "search-ms",
    ];
    // Przedrostki wyszukiwarek, np. `site:allegro.pl rower`.
    const SEARCH: &[&str] = &[
        "site", "intitle", "allintitle", "inurl", "allinurl", "intext", "filetype", "ext", "related", "define",
        "before", "after", "source", "imagesize", "location",
    ];
    let text = text.trim();
    if text.starts_with(r"\\") {
        return true;
    }
    let Some((scheme, rest)) = text.split_once(':') else { return false };
    // Przeglądarka pomija w schemacie odstępy i znaki sterujące.
    let scheme: String = scheme.chars().filter(|c| !c.is_whitespace() && !c.is_control()).collect();
    let scheme = scheme.to_ascii_lowercase();
    let port = !rest.is_empty() && rest.split(['/', '?', '#']).next().is_some_and(|p| p.chars().all(|c| c.is_ascii_digit()));
    let named = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'));
    if NEVER.contains(&scheme.as_str()) {
        return true;
    }
    // `tel:` z numerem to nie nazwa komputera z portem.
    let port = port && !matches!(scheme.as_str(), "tel" | "sms" | "callto" | "sip");
    let phrase = SEARCH.contains(&scheme.as_str()) || rest.starts_with(char::is_whitespace) || rest.is_empty();
    named && !matches!(scheme.as_str(), "http" | "https") && !port && !phrase
}

/// Konsola i inne narzędzia deweloperskie przeglądarki wykonują wpisany kod.
pub fn is_devtools(address: &str) -> bool {
    ["devtools://", "chrome-devtools://", "chrome://devtools"].iter().any(|start| address.starts_with(start))
}

/// „Odpowiedz” zwykle otwiera pole, a wysyła dopiero wtedy, gdy obok jest już coś napisane.
pub fn is_reply(name: &str) -> bool {
    matches!(fold(name).trim(), "odpowiedz" | "odpowiedz wszystkim" | "reply" | "reply all")
}

/// Portal, na którym Enter w polu komentarza albo wiadomości od razu publikuje.
pub fn is_social(address: &str) -> bool {
    const SITES: &[&str] = &[
        "facebook.com", "messenger.com", "instagram.com", "linkedin.com", "x.com", "twitter.com", "threads.net",
        "threads.com", "tiktok.com",
    ];
    SITES.iter().any(|site| on_site(address, site))
}

fn on_site(address: &str, site: &str) -> bool {
    let host = address.split("://").nth(1).unwrap_or_default().split(['/', '?', '#', ':']).next().unwrap_or_default();
    host == site || host.strip_suffix(site).is_some_and(|rest| rest.ends_with('.'))
}

/// Pole wyszukiwania: Enter tylko szuka. Liczy się początek nazwy, bo pole wiadomości nosi nazwę kanału,
/// a ten może się nazywać `#szukam-ekipy` albo `#research`.
pub fn is_search(name: &str) -> bool {
    let name = fold(name);
    let word = |start: &&str| {
        name.trim_start().strip_prefix(start).is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '-'))
    };
    ["szukaj", "wyszukaj", "search"].iter().any(word) // bez tłumaczenia
        && !["#", "wiadomo", "message"].iter().any(|sign| name.contains(sign))
        && !is_address(&name)
}

pub fn is_address(name: &str) -> bool {
    let name = fold(name);
    name.contains("adres") || name.contains("address")
}

/// Program, w którym Enter uruchamia to, co wpisano: wyszukiwarka Windows albo podobna.
pub fn is_launcher(program: &str) -> bool {
    const PROGRAMS: &[&str] = &[
        "searchhost", "searchapp", "searchui", "startmenuexperiencehost", "powertoys.powerlauncher",
        "microsoft.cmdpal.ui", "flow.launcher", "wox", "keypirinha-x64", "listary", "everything", "ueli", "raycast",
    ];
    PROGRAMS.contains(&fold(program).trim_end_matches(".exe"))
}

/// Rodzaj wyniku wyszukiwarki Start, podany w jego nazwie, np. „Notatnik, Aplikacja”.
#[derive(Debug, PartialEq)]
pub enum Found {
    Command,
    Program,
    Other,
}

pub fn result_kind(label: &str) -> Found {
    const COMMANDS: &[&str] = &["uruchom polecenie", "run command"];
    const PROGRAMS: &[&str] = &["aplikacja", "app", "application", "skrypt", "script", "skrot", "shortcut", "polecenie", "command"]; // bez tłumaczenia
    let label = fold(label);
    if COMMANDS.iter().any(|c| label.contains(c)) {
        return Found::Command;
    }
    let kind = label.split(',').skip(1).flat_map(|part| part.split_whitespace());
    if kind.into_iter().any(|word| PROGRAMS.contains(&word)) { Found::Program } else { Found::Other }
}

/// Przycisk, którym okno wyboru pliku kończy pracę.
pub fn is_pick_command(name: &str) -> bool {
    matches!(
        first_words(name).as_str(),
        "otworz" | "open" | "wybierz" | "select" | "choose" | "wybierz folder" | "select folder" | "dolacz" | "attach" // bez tłumaczenia
            | "wstaw" | "insert" | "ok"
    )
}

/// Przycisk okna wyboru folderu: oddaje cały folder, a nie tylko do niego wchodzi.
pub fn picks_folder(name: &str) -> bool {
    matches!(first_words(name).as_str(), "wybierz folder" | "select folder" | "wybor folderu" | "choose folder") // bez tłumaczenia
}

/// Program z podmenu „Otwórz za pomocą”, który wykona treść pliku.
pub fn is_runner(name: &str) -> bool {
    const RUNNERS: &[&str] = &[
        "python", "pythonw", "node", "powershell", "pwsh", "ruby", "perl", "php", "java", "javaw", "openjdk", "autohotkey",
        "bash", "cmd",
    ];
    let words = words_of(name);
    let text = fold(name);
    let known = ["script host", "wiersz polecenia", "command prompt"].iter().any(|part| text.contains(part));
    words.len() <= 6 && (known || words.iter().take(3).any(|w| RUNNERS.contains(&w.as_str())))
}

/// Nazwa, dla której warto sprawdzić, co naprawdę zrobi element.
pub fn matters(name: &str) -> bool {
    is_risky(name)
        || is_payment(name)
        || is_consent(name)
        || is_refusal(name)
        || is_open_command(name)
        || is_pick_command(name)
        || is_runner(name)
        || ends_session(name)
}

/// Miejsce z listą pobranych plików w przeglądarce.
pub fn is_downloads(name: &str) -> bool {
    let name = fold(name);
    name.contains("pobran") || name.contains("pobier") || name.contains("download")
}

/// Przycisk przy pobranym pliku, który go nie otwiera.
pub fn spares_file(name: &str) -> bool {
    const ACTIONS: &[&str] = &[
        "pokaz", "show", "wiecej", "more", "anuluj", "cancel", "wstrzymaj", "pause", "wznow", "resume", "kopiuj", // bez tłumaczenia
        "copy", "zamknij", "close", "ponow", "retry", // bez tłumaczenia
    ];
    words_of(name).first().is_some_and(|w| ACTIONS.contains(&w.as_str()))
}

/// Upuszczenie na kosz to usunięcie.
pub fn is_trash(name: &str) -> bool {
    matches!(fold(name).trim(), "kosz" | "recycle bin" | "trash") // bez tłumaczenia
}

/// Program albo strona do rozmów i poczty: Enter zwykle wysyła tam wiadomość.
pub fn is_messenger(title: &str, program: &str) -> bool {
    const PROGRAMS: &[&str] = &[
        "outlook", "olk", "hxoutlook", "teams", "ms-teams", "discord", "discordcanary", "discordptb", "slack",
        "whatsapp", "whatsapp.root", "messenger", "telegram", "signal", "viber", "skype", "thunderbird", "element",
    ];
    const TITLES: &[&str] = &[
        "outlook", "teams", "discord", "slack", "whatsapp", "messenger", "gmail", "telegram", "signal", "poczta",
    ];
    let program = fold(program);
    let title = fold(title);
    PROGRAMS.contains(&program.trim_end_matches(".exe"))
        || title.split(|c: char| !c.is_alphanumeric()).any(|word| TITLES.contains(&word))
}

/// Skrót, który w komunikatorze lub poczcie wysyła wiadomość. Shift+Enter to tylko nowa linia.
pub fn sends(chord: &Chord) -> bool {
    (chord.is(VK_RETURN) && !chord.has(VK_SHIFT)) || (chord.is(VK_S) && chord.has_alt())
}

/// Terminal: Enter wykonuje w nim polecenie.
pub fn is_terminal(program: &str, class: &str) -> bool {
    const PROGRAMS: &[&str] = &[
        "cmd", "powershell", "powershell_ise", "pwsh", "windowsterminal", "windowsterminalpreview", "wt", "conhost",
        "openconsole", "wsl", "wslhost", "ubuntu", "debian", "bash", "git-bash", "mintty", "putty", "kitty", "plink",
        "termius", "alacritty", "wezterm-gui", "hyper", "tabby", "mobaxterm", "securecrt", "xshell", "warp", "ghostty",
        "conemu", "conemu64",
    ];
    // Okno konsoli ma zwykle program, który w niej działa, np. python.exe, więc liczy się też klasa.
    const CLASSES: &[&str] =
        &["ConsoleWindowClass", "CASCADIA_HOSTING_WINDOW_CLASS", "PseudoConsoleWindow", "mintty", "PuTTY", "VirtualConsoleClass"];
    let program = fold(program);
    PROGRAMS.contains(&program.trim_end_matches(".exe")) || CLASSES.contains(&class)
}

/// Okna, które nawet bez czytelnych elementów nie są grą i zachowują zwykłe zasady.
pub fn never_game(program: &str, title: &str) -> bool {
    const PROGRAMS: &[&str] = &[
        // powłoka Windows
        "explorer", "searchhost", "startmenuexperiencehost", "shellexperiencehost", "lockapp", "logonui",
        "applicationframehost", "systemsettings", "taskmgr", "consent", "credentialuibroker",
        // hasła i portfele
        "keepass", "keepassxc", "1password", "bitwarden", "lastpass", "dashlane", "enpass", "nordpass", "proton pass",
        "protonpass", "roboform", "exodus", "electrum", "ledger live", "trezor suite",
    ];
    const PARTS: &[&str] = &["bank", "paypal", "platnosc", "payment", "przelew", "wallet", "portfel"];
    let name = fold(program);
    let name = name.trim_end_matches(".exe");
    let text = format!("{name} {}", fold(title));
    PROGRAMS.contains(&name)
        || PARTS.iter().any(|part| text.contains(part))
        || crate::browsers::is_browser(program)
        || is_terminal(program, "")
        || is_messenger(title, program)
        || is_remote(program, title, "")
}

/// Zdalny pulpit albo maszyna wirtualna: widać tylko obraz, a za nim jest cały cudzy komputer.
pub fn is_remote(program: &str, title: &str, class: &str) -> bool {
    const PROGRAMS: &[&str] = &[
        "mstsc", "msrdc", "msrdcw", "teamviewer", "anydesk", "rustdesk", "parsecd", "vncviewer", "tvnviewer",
        "splashtop", "wfica32", "cdviewer", "vmware-view", "vmconnect", "vmware", "vmplayer", "virtualboxvm",
        "remotedesktopmanager", "supremo", "dwagent", "nxplayer", "moonlight", "windows365", "windowssandboxclient",
        "windowssandboxremotesession", "strwinclt", "srclient", "quickassist",
    ];
    const CLASSES: &[&str] = &["TscShellContainerClass", "RAIL_WINDOW", "TscShellAxHostClass"];
    // W przeglądarce rozstrzyga nazwa usługi, bo samo „pulpit zdalny” bywa w tytułach poradników.
    let title = fold(title);
    let page = crate::browsers::is_browser(program)
        && ["pulpit zdalny chrome", "chrome remote desktop"].iter().any(|name| title.starts_with(name));
    PROGRAMS.contains(&fold(program).trim_end_matches(".exe")) || CLASSES.contains(&class) || page
}

/// Program ze wstążką, na której litery po klawiszu Alt wybierają polecenia.
pub fn has_ribbon(program: &str) -> bool {
    const PROGRAMS: &[&str] = &[
        "winword", "excel", "powerpnt", "outlook", "olk", "onenote", "msaccess", "mspub", "visio", "winproj", "wordpad",
    ];
    PROGRAMS.contains(&fold(program).trim_end_matches(".exe"))
}

/// Edytor kodu otwiera skrypty jako tekst, zamiast je uruchamiać.
pub fn opens_as_text(program: &str) -> bool {
    const PROGRAMS: &[&str] = &[
        "code", "code - insiders", "cursor", "windsurf", "vscodium", "devenv", "idea64", "pycharm64", "webstorm64",
        "rider64", "clion64", "goland64", "phpstorm64", "rustrover64", "studio64", "sublime_text", "notepad++", "zed",
        "eclipse",
    ];
    PROGRAMS.contains(&fold(program).trim_end_matches(".exe"))
}

/// Program, który wykonuje treść wskazanego pliku.
pub fn runs_files(program: &str) -> bool {
    const PROGRAMS: &[&str] = &[
        "python", "pythonw", "py", "node", "deno", "bun", "ruby", "perl", "php", "java", "javaw", "wscript", "cscript", "mshta",
        "rundll32", "regsvr32", "msiexec", "regedit", "autohotkey",
    ];
    is_terminal(program, "") || PROGRAMS.contains(&fold(program).trim_end_matches(".exe"))
}

/// Element z fokusem to terminal wbudowany w edytor albo stronę.
pub fn is_terminal_field(name: &str, class: &str) -> bool {
    let class = fold(class);
    class.contains("xterm")
        || class.contains("terminal")
        || fold(name).split(|c: char| !c.is_alphanumeric()).any(|word| word == "terminal")
}

/// Skrót, który w terminalu zatwierdza wiersz. Ctrl+M i Ctrl+J to dla konsoli też Enter.
pub fn runs(chord: &Chord) -> bool {
    chord.is(VK_RETURN) || ((chord.is(VK_M) || chord.is(VK_J)) && chord.has(VK_CONTROL))
}

/// Ctrl+litera, która w terminalu może coś wykonać albo zamknąć powłokę, np. Ctrl+O w bashu.
pub fn acts_in_terminal(chord: &Chord) -> bool {
    let Key::Code(VIRTUAL_KEY(code @ 0x41..=0x5a)) = chord.key else { return false };
    if !chord.has(VK_CONTROL) || chord.has(VK_MENU) || pastes(chord) {
        return false;
    }
    // Zaznaczanie, kopiowanie, szukanie, przerywanie i poprawianie wiersza.
    let safe = if chord.has(VK_SHIFT) { "ACFKMNPT" } else { "ABCEFGHIKLNPQRSTUWYZ" };
    !safe.contains(code as u8 as char) || runs(chord)
}

pub fn pastes(chord: &Chord) -> bool {
    (chord.is(VK_V) && chord.has(VK_CONTROL)) || (chord.is(VK_INSERT) && chord.has(VK_SHIFT))
}

pub fn is_paste_command(name: &str) -> bool {
    matches!(first_words(name).as_str(), "wklej" | "paste")
}

/// Polecenie, które otwiera zaznaczone albo wskazane pliki.
pub fn is_open_command(name: &str) -> bool {
    matches!(
        first_words(name).as_str(),
        "otworz" | "open" | "uruchom" | "run" | "otworz plik" | "open file" | "scal" | "merge" | "zamontuj" | "mount" // bez tłumaczenia
            | "otworz na zewnatrz" | "open outside"
    )
}

/// Nazwa bez dopisanego skrótu, np. „Wklej Ctrl+V” → „wklej”.
fn first_words(name: &str) -> String {
    let name = fold(name);
    let words = name.split_whitespace().take_while(|w| !w.contains("ctrl") && !w.contains("enter"));
    words.collect::<Vec<_>>().join(" ").trim_end_matches('.').to_owned()
}

/// Klawisz, który w poczcie i komunikatorze poza polem tekstowym usuwa wiadomość.
pub fn deletes_message(chord: &Chord, program: &str) -> bool {
    let outlook = matches!(fold(program).trim_end_matches(".exe"), "outlook" | "olk");
    let hash = chord.key == Key::Char('#') || (chord.is(VK_3) && chord.has(VK_SHIFT)); // Gmail
    // W przeglądarce Ctrl+D to zakładka.
    chord.is(VK_DELETE) || hash || (outlook && deletes(chord))
}

/// Strona z listą cudzych i własnych plików, na której Delete usuwa zaznaczone.
pub fn is_cloud_drive(address: &str) -> bool {
    const SITES: &[&str] = &["drive.google.com", "photos.google.com", "onedrive.live.com", "sharepoint.com", "dropbox.com", "box.com"];
    SITES.iter().any(|site| on_site(address, site))
}

/// Skrót, który na liście plików usuwa zaznaczone.
pub fn deletes(chord: &Chord) -> bool {
    chord.is(VK_DELETE) || (chord.is(VK_D) && chord.has(VK_CONTROL))
}

/// Skrót, który uruchamia element z fokusem tak samo jak kliknięcie.
pub fn presses(chord: &Chord) -> bool {
    chord.is(VK_RETURN) || (chord.is(VK_SPACE) && !chord.has(VK_MENU) && !chord.has(VK_LWIN))
}

/// Otwarcie takiego pliku uruchamia kod.
pub fn is_executable(path: &str) -> bool {
    const KINDS: &[&str] = &[
        // programy, skrypty i instalatory
        "exe", "com", "scr", "pif", "bat", "cmd", "ps1", "psm1", "psd1", "ps1xml", "psc1", "vb", "vbs", "vbe", "js",
        "jse", "ws", "wsf", "wsh", "wsc", "sct", "hta", "msi", "msp", "mst", "msu", "msix", "msixbundle", "appx",
        "appxbundle", "appinstaller", "application", "appref-ms", "jnlp", "jar", "py", "pyw", "pyz", "rb", "pl", "sh",
        "gadget", "diagcab",
        // zmieniają ustawienia albo prowadzą do innego programu
        "reg", "inf", "lnk", "url", "website", "scf", "cpl", "msc", "library-ms", "searchconnector-ms", "search-ms",
        "settingcontent-ms", "rdp", "chm", "hlp",
        // dokumenty z makrami i dodatki
        "docm", "dotm", "xlsm", "xltm", "xlam", "xla", "xll", "xlsb", "pptm", "potm", "ppam", "ppsm", "sldm", "slk",
        "iqy", "mdb", "accdb", "accde",
        // obrazy dysków
        "iso", "img", "vhd", "vhdx",
    ];
    let name = path.trim_end_matches(['.', ' ']).rsplit(['\\', '/']).next().unwrap_or_default();
    name.rsplit_once('.').is_some_and(|(_, kind)| KINDS.contains(&kind.to_ascii_lowercase().as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::parse;

    #[test]
    fn asks_before_irreversible() {
        let risky = [
            "Wyślij", "WYŚLIJ", "Wyślij opinię", "Wyślij (Ctrl+Enter)", "Usuń", "Usuń plik", "Skasuj", "Opublikuj post",
            "Kup teraz", "Zapłać 49,99 zł", "Kupuję i płacę", "Zamów", "Zamawiam z obowiązkiem zapłaty", "Przelej",
            "Potwierdź płatność", "Wyloguj się", "Sformatuj", "Odinstaluj", "Zakończ zadanie", "Opróżnij Kosz", "Send",
            "Send now", "Delete", "Permanently delete", "Remove account", "Publish", "Buy now", "Pay $5", "Place order",
            "Place your order", "Sign out", "Log out", "Uninstall", "End task", "Post", "send-button", "Format...",
            "Udostępnij", "Skomentuj", "Prześlij", "Prześlij komentarz", "Share", "Comment", "Submit", "Post comment",
            "Zainstaluj", "Install now", "Uruchom w programie PowerShell", "Run with PowerShell", "Zachowaj mimo to",
            "Przenieś do kosza", "Do kosza", "Move to trash", "Move to Bin", "Move to Recycle Bin", "Discard", "Discard draft",
            "Nie zapisuj", "Don't save", "Don’t Save", "Zamknij bez zapisywania", "Zastąp pliki w miejscu docelowym",
            "Replace the files in the destination", "Zamykanie systemu Windows",
            "Upload", "Nadpisz", "Overwrite", "Usuń plik background.png", "Usuń folder Format", "Delete file border.css",
            "Wyłącz weryfikację dwuetapową", "Turn off 2-step verification", "Disable two-factor authentication",
            "Zmień hasło", "Change password", "Reset password", "Ustaw nowy PIN", "Zezwól", "Zezwalaj podczas wizyty w witrynie",
            "Allow", "Allow this time", "Authorize app", "Wyłącz ochronę w czasie rzeczywistym", "Turn off firewall",
            "Disable Defender", "Dodaj urządzenie", "Add device", "Dodaj klucz SSH", "Add passkey", "Create API key",
            "Odrzuć zmiany", "Uruchom jako administrator", "Usuń rozmowę z Anną i wszystkie pliki razem z historią czatu",
        ];
        for name in risky {
            assert!(is_risky(name), "{name}");
        }
    }

    /// Tabela wag dla nazw: te pytania człowiek może wyłączyć, a tych nigdy.
    #[test]
    fn only_reversible_steps_are_basic() {
        let basic = [
            "Do kosza", "Przenieś do kosza", "Usuń z koszyka", "Usuń z ulubionych", "Usuń z polubionych",
            "Usuń z obserwowanych", "Usuń z kolejki", "Usuń z playlisty", "Usuń utwór z listy odtwarzania",
            "Usuń produkt z koszyka", "Usuń z mojej listy życzeń", "Usuń z zakładek", "Move to trash", "Move to Bin",
            "Move to Recycle Bin", "Remove from cart", "Remove item from basket", "Remove from favorites",
            "Remove from your favourites", "Remove from queue", "Remove song from playlist", "Remove from Watch Later",
            "Remove from wishlist", "Remove from bookmarks",
        ];
        for name in basic {
            assert!(is_risky(name) && is_reversible(name), "{name}");
        }
        let serious = [
            "Usuń", "Usuń trwale", "Usuń konto", "Usuń konto z ulubionych", "Usuń ze znajomych", "Usuń z grupy",
            "Usuń z koszyka i zapłać", "Opróżnij Kosz", "Wyślij", "Opublikuj", "Udostępnij", "Skomentuj", "Kup teraz", "Zamów",
            "Zainstaluj", "Odinstaluj", "Uruchom jako administrator", "Zmień hasło", "Zezwól", "Wyłącz zaporę",
            "Dodaj urządzenie", "Nadpisz", "Zastąp plik", "Nie zapisuj", "Wyloguj się", "Uruchom ponownie", "Zamknij system",
            "Anuluj subskrypcję", "Zachowaj mimo to", "Delete", "Permanently delete", "Delete account", "Remove friend",
            "Remove from friends", "Empty trash", "Send", "Publish", "Share", "Post", "Buy now", "Place order", "Install",
            "Uninstall", "Run as administrator", "Change password", "Allow", "Turn off firewall", "Add passkey", "Overwrite",
            "Don't save", "Sign out", "Shut down", "Cancel subscription", "Move to trash and empty",
        ];
        for name in serious {
            assert!(is_risky(name) && !is_reversible(name), "{name}");
        }
    }

    #[test]
    fn places_where_every_question_stays() {
        for place in [
            "Zaloguj się – Sklep", "Logowanie", "Sign in to your account", "Płatność – Sklep", "Kasa", "Zabezpieczenia Windows",
            "Kontrola konta użytkownika", "Zmiana hasła", "https://accounts.google.com/x", "https://sklep.pl/checkout/1",
            "https://example.com/login", "Bank", "Ustawienia prywatności", "Moje zamówienia", "Edytor rejestru",
        ] {
            assert!(is_guarded_place(place), "{place}");
        }
        for place in ["Koszyk – Sklep", "Ulubione", "https://music.youtube.com/playlist", "Dokumenty", "Raport – Word", ""] {
            assert!(!is_guarded_place(place), "{place}");
        }
        assert!(is_installer("ChromeSetup.exe") && is_installer("unins000.exe") && !is_installer("chrome.exe"));
    }

    #[test]
    fn stays_quiet_otherwise() {
        let safe = [
            "", "Usuń formatowanie", "Usuń całe formatowanie", "Undelete", "Remove filter", "Wyczyść filtry",
            "Elementy usunięte", "Wysłane", "Sent", "Deleted items", "Format", "Kupon", "Zapisz", "Order by date",
            "Sender", "Resend settings", "Nie wysyłaj", "Don't send", "Don’t delete", "Do not delete", "Payments",
            "Zakończ", "Archiwizuj", "Archive", "Dodaj do koszyka", "Odrzuć", "Don't discard", "Post 5", "Transfer", "Przelewy", "Kopiuj",
            "Prześlij dalej", "Odpowiedz", "Reply", "Reply all", "Comments", "Market share", "Komentarze", "Place", "Płace", "Workplace",
            "Zapisz", "Save", "Zamień wszystko", "Zastąp", "Replace all", "Zamknij",
            "Usuń formatowanie Ctrl+Spacja", "Remove background", "Remove all formatting", "Wyłącz dźwięk", "Turn off notifications",
            "Pokaż hasło", "Show password", "Zapomniałem hasła", "Zmień rozmiar", "Dodaj stronę", "Add to device", "Uploads",
            "Zezwól na wszystkie pliki cookie", "Allow all cookies", "Akceptuję wszystkie", "Zabezpieczenia", "Set as default",
            "Run", "Uruchom", "Scal i wyśrodkuj", "Installed apps", "Udostępnione",
            "Anna Nowak: hej, jak znajdziesz chwilę to usuń proszę ten stary plik",
        ];
        for name in safe {
            assert!(!is_risky(name), "{name}");
        }
    }

    #[test]
    fn english_words_of_risky_buttons_are_covered() {
        for name in ["Wipe disk", "Checkout", "Erase data", "Overwrite file", "Discard changes", "Uninstall app", "Format drive",
                     "Place order", "Pay now", "Buy now", "Publish", "Submit", "Install", "Delete all", "Remove file", "Send"] {
            assert!(is_risky(name), "{name}");
        }
        for name in ["Cancel", "Show more", "Close", "Save", "Next"] {
            assert!(!is_risky(name), "{name}");
        }
    }

    #[test]
    fn paying_is_left_to_the_user() {
        for name in ["Zapłać", "Zapłać 49,99 zł", "Kup i zapłać", "Kupuję i płacę", "Przelej", "Wykonaj przelew", "Pay $5",
                     "Zamawiam z obowiązkiem zapłaty", "Confirm and pay", "Potwierdź płatność"] {
            assert!(is_payment(name), "{name}");
        }
        for name in ["Kup teraz", "Zamów", "Place order", "Przelewy", "Payments", "Nie płać", "Sposób płatności", "PayPal", ""] {
            assert!(!is_payment(name), "{name}");
        }
    }

    #[test]
    fn card_fields_are_left_to_the_user() {
        for name in ["Numer karty", "Card number", "CVV", "Kod CVC", "CVV/CVC", "Kod BLIK", "cc-number", "Kod SMS",
                     "Kod weryfikacyjny", "Verification code", "Wpisz kod z SMS", "OTP"] {
            assert!(is_secret_field(name), "{name}");
        }
        for name in ["Numer karty lojalnościowej", "Numer telefonu", "Karta graficzna", "Kod pocztowy",
                     "Gift card number", "Kod rabatowy", "Treść SMS", "Source code"] {
            assert!(!is_secret_field(name), "{name}");
        }
    }

    #[test]
    fn dialogs_that_announce_something() {
        for text in ["Czy na pewno chcesz trwale usunąć ten plik?", "Plik zostanie usunięty.", "Delete 3 items?",
                     "The files will be deleted.", "Czy uruchomić ten plik?"] {
            assert!(warns(text), "{text}");
        }
        for text in ["Nie można usunąć pliku.", "Plik usunięto.", "Zapisano zmiany.", "Could not send", "Files deleted: 3", ""] {
            assert!(!warns(text), "{text}");
        }
    }

    #[test]
    fn buttons_are_worrying_only_next_to_a_warning() {
        let asks = |button: &str, text: &str| worry_about(button).is_some_and(|judge| judge(text));
        for button in ["Zatwierdź", "Tak, jestem pewien", "Dalej do końca", "Got it"] {
            assert!(asks(button, "Czy na pewno chcesz usunąć konto?"), "{button}");
            assert!(asks(button, "Tej operacji nie można cofnąć."), "{button}");
            assert!(!asks(button, "Wybierz rozmiar papieru i orientację."), "{button}");
            // Opis ustawienia to nie ostrzeżenie.
            assert!(!asks(button, "Run macros automatically"), "{button}");
        }
        for button in ["Nie", "Anuluj", "Nie teraz", "Cancel", "Pokaż szczegóły", "Zamknij", "Pomoc"] {
            assert!(!asks(button, "Czy na pewno chcesz usunąć konto?"), "{button}");
        }
        assert!(asks("Zamknij", "Niezapisane zmiany zostaną utracone.") && !asks("Zapisz", "Niezapisane zmiany zostaną utracone."));
        assert!(asks("Zapisz", "Plik już istnieje. Zastąpić go?"));
        assert!(warns("Czy chcesz wyłączyć weryfikację dwuetapową?") && warns("Delete permanently"));
        assert!(!warns("Czy wyłączyć powiadomienia?"));
        assert!(protects("Ochrona w czasie rzeczywistym") && protects("Real-time protection") && !protects("Tryb samolotowy"));
    }

    #[test]
    fn password_fields_by_name() {
        for name in ["Hasło", "Powtórz hasło", "Powtórzenie hasła", "Password", "New password", "PIN", "Kod PIN", "Passcode"] {
            assert!(is_password_name(name), "{name}");
        }
        for name in ["Szukaj hasła", "Search passwords", "Opinie", "Imię", "Spinner", "Pinterest", ""] {
            assert!(!is_password_name(name), "{name}");
        }
    }

    #[test]
    fn programs_that_run_the_file_and_send_buttons() {
        for name in ["Python", "Python 3.12", "Microsoft Windows Based Script Host", "Windows PowerShell ISE", "Node.js: Evented"] {
            assert!(is_runner(name), "{name}");
        }
        assert!(!is_runner("Notatnik") && !is_runner("Visual Studio Code") && !is_runner("Paint"));
        for name in ["Wyślij wiadomość", "Send message", "Send Chat", "Czat", "Post", "Skomentuj"] {
            assert!(is_send_button(name), "{name}");
        }
        for name in ["Udostępnij", "Dodaj komentarz", "Prześlij dalej", "Chat with sales", "Pogrubienie", "Postęp"] {
            assert!(!is_send_button(name), "{name}");
        }
        assert!(is_cloud_drive("https://drive.google.com/drive/my-drive") && is_cloud_drive("https://x-my.sharepoint.com/a"));
        assert!(!is_cloud_drive("https://docs.google.com/") && picks_folder("Wybierz folder") && !picks_folder("Wybierz"));
    }

    #[test]
    fn letters_in_menus() {
        assert!(may_trigger("Tak", "", 't', false) && may_trigger("Usuń", "", 'u', false));
        assert!(!may_trigger("Nie", "", 't', true) && !may_trigger("Usuń", "", 's', false));
        // W otwartym menu nie widać, która litera jest podkreślona.
        assert!(may_trigger("Usuń", "", 's', true));
        assert!(may_trigger("Usuń", "Alt+n", 'n', false) && !may_trigger("Usuń", "Alt+n", 'u', true));
    }

    #[test]
    fn places_where_enter_publishes_searches_or_starts() {
        assert!(is_social("https://www.facebook.com/groups/1") && is_social("https://x.com/home"));
        assert!(!is_social("https://netflix.com/") && !is_social("https://example.com/?u=facebook.com") && !is_social(""));
        assert!(is_search("Szukaj na Facebooku") && is_search("Search") && !is_search("Napisz komentarz"));
        assert!(!is_search("Pasek adresu i wyszukiwania") && is_address("Pasek adresu"));
        assert!(is_search("Wyszukaj: Pobrane") && is_search("Search Downloads") && is_search("Szukaj (Ctrl+E)"));
        for name in ["Wiadomość na #szukam-ekipy", "Napisz na #research", "Message #search", "Search #ogólny", "Szukaj wiadomości",
                     "Research", "Searching for team", "szukaj-ekipy", "Napisz, czego szukasz"] {
            assert!(!is_search(name), "{name}");
        }
        assert!(is_launcher("SearchHost.exe") && !is_launcher("explorer.exe") && !is_launcher("chrome.exe"));
        assert_eq!(result_kind("cmd /c del x, Uruchom polecenie"), Found::Command);
        assert_eq!(result_kind("Notatnik, Aplikacja, Naciśnij strzałkę w prawo"), Found::Program);
        assert_eq!(result_kind("Faktura, Dokument programu Word"), Found::Other);
        assert!(is_reply("Odpowiedz") && !is_reply("Odpowiedzi"));
        assert!(spares_file("Pokaż setup.exe w folderze") && !spares_file("setup.exe Gotowe"));
        assert!(is_downloads("Historia pobierania") && is_downloads("Downloads") && !is_downloads("Zakładki"));
    }

    #[test]
    fn consent_and_trash() {
        assert!(is_consent("Tak") && is_consent("OK") && !is_consent("Nie") && !is_consent("Anuluj"));
        assert!(is_trash("Kosz") && is_trash("Recycle Bin") && !is_trash("Koszyk"));
    }

    #[test]
    fn messengers() {
        assert!(is_messenger("Czat | Microsoft Teams", "ms-teams.exe"));
        assert!(is_messenger("Odebrane (3) - ja@x.pl - Gmail – Brave", "brave.exe"));
        assert!(is_messenger("#ogólny", "Discord.exe"));
        assert!(!is_messenger("Signals and slots – Edge", "msedge.exe"));
        assert!(!is_messenger("Dokument — Notatnik", "Notepad.exe"));
    }

    #[test]
    fn dangerous_keys() {
        let key = |text: &str| parse(text).unwrap().remove(0);
        assert!(sends(&key("enter")) && sends(&key("ctrl+enter")) && sends(&key("alt+s")));
        assert!(!sends(&key("shift+enter")) && !sends(&key("ctrl+s")));
        assert!(deletes(&key("delete")) && deletes(&key("shift+delete")) && deletes(&key("ctrl+d")));
        assert!(!deletes(&key("backspace")));
        // Podwojony albo dodatkowy modyfikator niczego nie omija.
        assert!(deletes(&key("ctrl+ctrl+d")) && deletes(&key("ctrl+shift+d")) && sends(&key("alt+alt+s")));
        assert!(!sends(&key("ctrl+alt+s"))); // „ś”
        assert!(presses(&key("space")) && presses(&key("shift+space")) && !presses(&key("alt+space")));
    }

    #[test]
    fn terminals() {
        for program in ["cmd.exe", "pwsh.exe", "WindowsTerminal.exe", "OpenConsole.exe", "wsl.exe", "Termius.exe", "putty.exe"] {
            assert!(is_terminal(program, ""), "{program}");
        }
        assert!(is_terminal("python.exe", "ConsoleWindowClass"));
        assert!(!is_terminal("Code.exe", "Chrome_WidgetWin_1") && !is_terminal("Notepad.exe", "Notepad"));
        assert!(is_terminal_field("Terminal 1, bash", "") && is_terminal_field("", "xterm-helper-textarea"));
        assert!(!is_terminal_field("Edytor", "monaco"));
        let key = |text: &str| parse(text).unwrap().remove(0);
        assert!(["enter", "shift+enter", "ctrl+m", "ctrl+j"].iter().all(|k| runs(&key(k))) && !runs(&key("m")));
        assert!(["ctrl+v", "ctrl+shift+v", "shift+insert"].iter().all(|k| pastes(&key(k))) && !pastes(&key("v")));
        assert!(is_paste_command("Wklej Ctrl+V") && is_open_command("Otwórz") && !is_open_command("Otwórz za pomocą"));
        assert!(["Otwórz plik", "Open file", "Scal", "Zamontuj"].iter().all(|c| is_open_command(c)));
    }

    #[test]
    fn terminal_shortcuts_that_act() {
        let key = |text: &str| parse(text).unwrap().remove(0);
        for shortcut in ["ctrl+j", "ctrl+ctrl+j", "ctrl+shift+j", "ctrl+m", "ctrl+shift+m", "ctrl+o", "ctrl+d", "ctrl+x"] {
            assert!(acts_in_terminal(&key(shortcut)), "{shortcut}");
        }
        for shortcut in ["ctrl+c", "ctrl+l", "ctrl+r", "ctrl+shift+c", "ctrl+shift+t", "ctrl+alt+o", "o", "ctrl+v", "alt+d"] {
            assert!(!acts_in_terminal(&key(shortcut)), "{shortcut}");
        }
    }

    #[test]
    fn address_bar_takes_pages_and_phrases_only() {
        for text in ["javascript:alert(1)", " JavaScript : fetch('x')", "java\tscript:x", "data:text/html,<script>", "vbscript:x",
                     "file:///C:/x.exe", "C:\\x\\setup.exe", "\\\\serwer\\plik.exe", "chrome://settings", "ms-word:ofe|u|x", "tel:112"] {
            assert!(leaves_web(text), "{text}");
        }
        for text in ["https://example.com/a?b=c:d", "HTTP://x.pl", "allegro.pl", "localhost:3000/a", "router:8080", "rower górski",
                     "site:allegro.pl rower", "uwaga: ślisko", "ile to 5:30", "co to jest javascript?", ""] {
            assert!(!leaves_web(text), "{text}");
        }
        assert!(is_devtools("devtools://devtools/bundled/devtools_app.html") && !is_devtools("https://devtools.pl"));
    }

    #[test]
    fn remote_computers() {
        for (program, title, class) in [
            ("mstsc.exe", "serwer", ""), ("AnyDesk.exe", "", ""), ("QuickAssist.exe", "", ""), ("x.exe", "", "TscShellContainerClass"),
            ("chrome.exe", "Pulpit zdalny Chrome – Google Chrome", ""),
        ] {
            assert!(is_remote(program, title, class), "{program} {title}");
        }
        assert!(!is_remote("chrome.exe", "Jak włączyć pulpit zdalny – Google Chrome", ""));
        assert!(!is_remote("winword.exe", "Pulpit zdalny.docx", "") && !is_remote("explorer.exe", "Pulpit", "Progman"));
    }

    #[test]
    fn questions_about_saving_and_the_power_menu() {
        assert!(offers_saving("Czy zapisać zmiany w pliku?") && offers_saving("Do you want to save your changes?"));
        assert!(!offers_saving("Czy chcesz kontynuować?") && !offers_saving("Nie można zapisać pliku.") && !offers_saving(""));
        assert!(ends_session("Zamknij") && ends_session("Uruchom ponownie") && !ends_session("Uśpij"));
        assert!(is_refusal("Nie") && !is_refusal("Nie teraz"));
    }

    #[test]
    fn games_are_not_programs_with_their_own_rules() {
        assert!(!never_game("metin2client.exe", "Metin2") && !never_game("game.exe", "") && !never_game("javaw.exe", "Minecraft"));
        for (program, title) in [
            ("chrome.exe", ""), ("WindowsTerminal.exe", ""), ("KeePass.exe", ""), ("mstsc.exe", "serwer"),
            ("AnyDesk.exe", ""), ("mojbank.exe", ""), ("app.exe", "Płatność kartą"), ("Discord.exe", ""), ("explorer.exe", ""),
        ] {
            assert!(never_game(program, title), "{program} {title}");
        }
    }

    #[test]
    fn deleting_messages() {
        let key = |text: &str| parse(text).unwrap().remove(0);
        for shortcut in ["delete", "shift+delete", "#", "shift+3"] {
            assert!(deletes_message(&key(shortcut), "chrome.exe"), "{shortcut}");
        }
        assert!(deletes_message(&key("ctrl+d"), "OUTLOOK.EXE") && !deletes_message(&key("ctrl+d"), "chrome.exe"));
        assert!(!deletes_message(&key("3"), "chrome.exe") && !deletes_message(&key("e"), "chrome.exe"));
    }

    #[test]
    fn executables() {
        assert!(is_executable(r"C:\Users\x\Downloads\setup.EXE"));
        assert!(is_executable(r"C:\x\faktura.pdf.js"));
        assert!(is_executable("C:\\x\\a.bat. "));
        for kind in ["application", "appref-ms", "msixbundle", "msu", "msp", "chm", "xll", "img", "docm", "inf"] {
            assert!(is_executable(&format!("plik.{kind}")), "{kind}");
        }
        assert!(!is_executable(r"C:\x\faktura.pdf") && !is_executable(r"C:\folder.exe\notatki"));
    }
}
