//! Logowanie do Google w Centrum, w dziale Połączenia. Zgodę człowiek daje w swojej przeglądarce, a tutaj zostaje przepustka
//! tylko do odczytu, w Menedżerze poświadczeń Windows. Kalendarze z konta stają na tej samej liście co te z adresów.
//!
//! Dockyard przedstawia się w Google plikiem google-client.json z folderu ustawień (docs/google-sign-in.md). Bez niego
//! i bez klienta wpisanego przy budowaniu strona nie wspomina o logowaniu.

use super::{credential, free_id, free_tone, open, put_back, seconds, sorry, tell, tidy, wake, Board, Calendars, Entry, LIMIT, MOST};
use crate::{config::Store, Reply};
use ::calendar::{
    google::{Account, Client, Listed, No, Place, SignIn},
    secret::{self, Source},
    Calendar, Trouble,
};
use serde::Serialize;
use std::{
    fs,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};
use tauri::{async_runtime::spawn_blocking, AppHandle, Manager};

/// Plik pobrany z Google Cloud.
const FILE: &str = "google-client.json";
/// Tyle człowiek ma na przeglądarkę.
const PATIENCE: Duration = Duration::from_secs(5 * 60);
/// Tyle czekamy, aż Google potwierdzi wylogowanie.
const FAREWELL: Duration = Duration::from_secs(10);

/// Pod tą nazwą logowanie widać w Menedżerze poświadczeń. Testy mają własną, żeby nie ruszyć prawdziwego.
fn pass_name() -> String {
    if cfg!(test) { format!("Dockyard test {}: Google", std::process::id()) } else { "Dockyard: Google".into() }
}

/// Zalogowane konto i trwające logowanie.
#[derive(Default)]
pub struct Desk {
    account: Mutex<Option<Arc<Account>>>,
    course: Mutex<Course>,
}

#[derive(Default)]
struct Course {
    /// Jest tylko w trakcie logowania. Służy też do poznania, czy to jeszcze to samo.
    stop: Option<Arc<AtomicBool>>,
    /// Google już odpowiedział.
    answered: bool,
    trouble: Option<Why>,
    /// Tyle kalendarzy się nie zmieściło.
    left: usize,
}

/// Dlaczego się nie udało. Słowa dobieramy dopiero dla strony, bo język może się w tym czasie zmienić.
#[derive(Debug, PartialEq)]
enum Why {
    No(No),
    /// Windows nie zapisał logowania. W środku jego własne słowa.
    Safe(String),
    Settings(String),
}

/// To, co o koncie widzi strona. Nie ma tu nic, po czym dałoby się poznać, czyje jest.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Seen {
    /// Czy Dockyard ma się czym przedstawić.
    ready: bool,
    account: Option<Stand>,
    step: Option<Step>,
    trouble: Option<String>,
    left: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Stand {
    In,
    /// Google wylogował Dockyard i trzeba zalogować się jeszcze raz.
    Out,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Step {
    /// Teraz kolej na człowieka.
    Browser,
    Reading,
}

impl Desk {
    pub fn open() -> Self {
        Self { account: Mutex::new(secret::read_pass(&pass_name()).map(Account::new).map(Arc::new)), course: Mutex::default() }
    }

    fn account(&self) -> Option<Arc<Account>> {
        self.account.lock().unwrap().clone()
    }

    /// Czy Google jeszcze nas zna.
    pub fn works(&self) -> bool {
        self.account().is_some_and(|account| !account.is_out())
    }

    /// Czy na stronie jest teraz guzik logowania.
    pub fn offered(&self, store: &Store) -> bool {
        client(store.folder()).is_some() && !self.works()
    }

    /// Zmienia przebieg logowania, o ile to dalej to samo. Po „Anuluj” mogło się już zacząć następne.
    fn change(&self, stop: &Arc<AtomicBool>, change: impl FnOnce(&mut Course)) {
        let mut course = self.course.lock().unwrap();
        if course.stop.as_ref().is_some_and(|now| Arc::ptr_eq(now, stop)) {
            change(&mut course);
        }
    }

    /// Przerywa logowanie, jeśli jakieś trwa, i zapomina, jak poszło poprzednie.
    fn call_off(&self) {
        let course = std::mem::take(&mut *self.course.lock().unwrap());
        if let Some(stop) = course.stop {
            stop.store(true, SeqCst);
        }
    }

    /// Ktoś odłączył kalendarz, więc „nie zmieściły się” nie musi być już prawdą.
    pub fn has_room(&self) {
        self.course.lock().unwrap().left = 0;
    }

    /// `some`: na liście jest kalendarz z Google.
    pub fn seen(&self, store: &Store, some: bool) -> Seen {
        let account = match self.account() {
            Some(account) if !account.is_out() => Some(Stand::In),
            None if !some => None,
            _ => Some(Stand::Out), // także wtedy, gdy ktoś usunął samo logowanie w Windows
        };
        let course = self.course.lock().unwrap();
        let step = course.stop.as_ref().map(|_| if course.answered { Step::Reading } else { Step::Browser });
        Seen { ready: client(store.folder()).is_some(), account, step, trouble: course.trouble.as_ref().map(why), left: course.left }
    }
}

/// Czym Dockyard przedstawia się w Google. Plik można dołożyć w każdej chwili, więc szukamy go za każdym razem.
fn client(folder: &Path) -> Option<Client> {
    let own = fs::read(folder.join(FILE)).ok().and_then(|file| Client::from_file(&file));
    own.or_else(|| option_env!("DOCKYARD_GOOGLE_CLIENT").and_then(Client::from_pair))
}

pub fn load(app: &AppHandle, place: &Place) -> Result<Calendar, Trouble> {
    let state = app.state::<Calendars>();
    let account = state.google.account().ok_or(Trouble::SignedOut)?;
    let client = client(app.state::<Store>().folder()).ok_or(Trouble::Stranger)?;
    account.events(&client, place, seconds() as i64, LIMIT)
}

/// Nazwa, dopóki nie ma lepszej. Główny kalendarz Google nazywa adresem e-mail, a tego nie ma po co pokazywać.
pub fn name(place: &Place) -> String {
    if place.main { words::pick("Główny kalendarz", "Main calendar") } else { words::pick("Kalendarz Google", "Google Calendar") }.into()
}

/// Kłopot przy logowaniu.
fn why(why: &Why) -> String {
    let (list, events) = (words::pick("lista kalendarzy", "the list of calendars"), words::pick("wydarzenia", "the events"));
    match why {
        Why::No(No::Cancelled) => words::pick("Przerwano logowanie", "The sign-in was cancelled").into(),
        Why::No(No::Late) => words::pick("Minęło 5 minut bez odpowiedzi z przeglądarki. Zaloguj się jeszcze raz", "There was no answer from the browser for 5 minutes. Sign in again").into(),
        Why::No(No::Denied) => words::pick("Google nie dostał zgody, więc nic się nie zmieniło", "Google got no consent, so nothing has changed").into(),
        Why::No(No::Partly { list: true, events: true }) => words::say!("Brakuje obu zgód: {list} i {events}. Zaloguj się jeszcze raz i zaznacz je w Google", "Both consents are missing: {list} and {events}. Sign in again and select them in Google"),
        Why::No(No::Partly { list: lacks, .. }) => {
            let one = if *lacks { list } else { events };
            words::say!("Brakuje jednej zgody: {one}. Zaloguj się jeszcze raz i zaznacz w Google obie", "One consent is missing: {one}. Sign in again and select both in Google")
        }
        Why::No(No::Trouble(Trouble::Away)) => words::pick("Google nie odpowiada. Sprawdź internet i spróbuj ponownie", "Google does not answer. Check the internet and try again").into(),
        Why::No(No::Trouble(trouble @ (Trouble::Stranger | Trouble::TurnedOff))) => sorry(*trouble, true),
        Why::No(No::Trouble(_)) => words::pick("Google odpowiedział inaczej niż zwykle. Zaloguj się jeszcze raz", "Google answered in an unusual way. Sign in again").into(),
        Why::Safe(message) => words::say!("Windows nie zapisał logowania: {message}", "Windows did not save the sign-in: {message}"),
        Why::Settings(message) => message.clone(),
    }
}

/// Otwiera stronę Google w przeglądarce. Dalej pilnuje tego osobny wątek, więc Centrum można w tym czasie zamknąć.
#[tauri::command]
pub async fn calendars_sign_in(app: AppHandle) -> Reply<()> {
    let client = client(app.state::<Store>().folder()).ok_or_else(|| sorry(Trouble::Stranger, true))?;
    let stop = Arc::new(AtomicBool::new(false));
    let page = {
        let desk = &app.state::<Calendars>().google;
        let mut course = desk.course.lock().unwrap();
        if course.stop.is_some() || desk.works() {
            return Ok(()); // drugie kliknięcie niczego nie zaczyna od nowa
        }
        let sign_in = SignIn::begin(client).map_err(|e| words::say!("Windows nie pozwolił czekać na przeglądarkę: {e}", "Windows did not let Dockyard wait for the browser: {e}"))?;
        *course = Course { stop: Some(stop.clone()), ..Course::default() };
        let page = sign_in.page();
        let (app, stop) = (app.clone(), stop.clone());
        thread::spawn(move || watch(&app, sign_in, &stop));
        page
    };
    tell(&app);
    open(app.clone(), page).await.inspect_err(|_| call_off(&app))
}

#[tauri::command]
pub async fn calendars_sign_in_cancel(app: AppHandle) {
    call_off(&app);
}

fn call_off(app: &AppHandle) {
    app.state::<Calendars>().google.call_off();
    tell(app);
}

fn watch(app: &AppHandle, sign_in: SignIn, stop: &Arc<AtomicBool>) {
    let state = app.state::<Calendars>();
    let answered = || {
        state.google.change(stop, |course| course.answered = true);
        tell(app);
    };
    let ended = sign_in.finish(PATIENCE, stop, answered).map_err(Why::No).and_then(|(account, found)| {
        let account = Arc::new(account);
        settle(&app.state::<Store>(), &state, stop, &account, found)
    });
    state.google.change(stop, |course| {
        *course = match ended {
            Ok(left) => Course { left, ..Course::default() },
            Err(Why::No(No::Cancelled)) => Course::default(),
            Err(why) => Course { trouble: Some(why), ..Course::default() },
        }
    });
    tell(app);
    wake(app, true);
}

/// Co zmienia się na liście po zalogowaniu.
struct Plan {
    /// Kalendarze poprzedniego konta.
    gone: Vec<u8>,
    new: Vec<Listed>,
    left: usize,
}

/// `old` to numery kalendarzy z Google, które już są, a `others` to ile jest pozostałych.
fn plan(old: Vec<u8>, others: usize, same: bool, mut found: Vec<Listed>) -> Plan {
    if same && !old.is_empty() {
        return Plan { gone: Vec::new(), new: Vec::new(), left: 0 }; // wszystko zostaje tak, jak człowiek to ustawił
    }
    let left = found.len().saturating_sub(MOST.saturating_sub(others));
    found.truncate(found.len() - left);
    Plan { gone: old, new: found, left }
}

/// Wpisy dla nowych kalendarzy. Nazwa, która jest adresem e-mail, nie idzie do ustawień: strona dostanie ją z pamięci.
fn entries(kept: &[Entry], new: &[Listed]) -> Vec<Entry> {
    let mut list = kept.to_vec();
    for one in new {
        let name = one.name.as_deref().map(tidy).filter(|name| !name.contains('@')).unwrap_or_default();
        list.push(Entry { id: free_id(&list), name, color: free_tone(&list), on: true });
    }
    list.split_off(kept.len())
}

/// Zapisuje logowanie i kalendarze. Oddaje, ile się nie zmieściło; przy kłopocie zostaje to, co było.
fn settle(store: &Store, state: &Calendars, stop: &AtomicBool, account: &Arc<Account>, found: Vec<Listed>) -> Result<usize, Why> {
    let _turn = state.turn.lock().unwrap();
    if stop.load(SeqCst) {
        return Err(Why::No(No::Cancelled));
    }
    let listed = store.peek(|config| config.calendars.clone());
    let old = state.of_google();
    // Bez poprzedniej przepustki, na przykład usuniętej w Windows, o tym, czyje to konto, mówi główny kalendarz na liście.
    let same = state.google.account().map_or_else(
        || state.boards.lock().unwrap().values().any(|board| matches!(&board.source, Some(Source::Google(place)) if account.pass.owns(place))),
        |before| before.pass.is_of(&account.pass),
    );
    let others = listed.iter().filter(|entry| !old.contains(&entry.id)).count();
    let Plan { gone, new, left } = plan(old, others, same, found);
    let kept: Vec<_> = listed.into_iter().filter(|entry| !gone.contains(&entry.id)).collect();
    let fresh: Vec<_> = entries(&kept, &new).into_iter().zip(new.into_iter().map(|one| Source::Google(one.place))).collect();

    let (pass, sources) = (secret::read_pass(&pass_name()), fresh.iter().map(|(entry, _)| (entry.id, secret::read(&credential(entry.id)))).collect::<Vec<_>>());
    let undo = || {
        let _ = pass.map_or_else(|| secret::forget(&pass_name()), |pass| secret::write_pass(&pass_name(), &pass));
        sources.into_iter().for_each(|(id, before)| put_back(id, before));
    };
    let saved = secret::write_pass(&pass_name(), &account.pass).and_then(|()| fresh.iter().try_for_each(|(entry, source)| secret::write(&credential(entry.id), source)));
    if let Err(e) = saved {
        undo();
        return Err(Why::Safe(e.message()));
    }
    let list: Vec<_> = kept.into_iter().chain(fresh.iter().map(|(entry, _)| entry.clone())).collect();
    if let Err(message) = store.update(|config| config.calendars = list) {
        undo();
        return Err(Why::Settings(message));
    }
    let mut boards = state.boards.lock().unwrap();
    for id in gone {
        boards.remove(&id);
        if fresh.iter().all(|(entry, _)| entry.id != id) {
            let _ = secret::forget(&credential(id));
        }
    }
    boards.values_mut().filter(|board| board.is_google()).for_each(Board::again);
    boards.extend(fresh.into_iter().map(|(entry, source)| (entry.id, Board::of(source))));
    *state.google.account.lock().unwrap() = Some(account.clone());
    Ok(left)
}

/// Wylogowuje i zabiera kalendarze z tego konta. `false`: tutaj wszystko zniknęło, ale nie wiadomo, czy zgoda zniknęła też w Google.
#[tauri::command]
pub async fn calendars_sign_out(app: AppHandle) -> Reply<bool> {
    spawn_blocking(move || {
        let left = leave(&app.state::<Store>(), &app.state::<Calendars>());
        tell(&app);
        wake(&app, false);
        // Najpierw znika tutaj, bo na to internet nie jest potrzebny. Zgodę cofamy także wtedy, gdy nie zapisały się ustawienia: potem nie byłoby już czym.
        let (account, saved) = left?;
        let confirmed = account.is_none_or(|account| account.is_out() || account.revoke(FAREWELL));
        saved.map(|()| confirmed)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Konto, które trzeba jeszcze pożegnać w Google, i czy zapisały się ustawienia.
fn leave(store: &Store, state: &Calendars) -> Reply<(Option<Arc<Account>>, Reply<()>)> {
    let _turn = state.turn.lock().unwrap();
    state.google.call_off(); // rozpoczęte ponowne logowanie nie ma już komu przywracać kalendarzy
    let ours = state.of_google();
    let names = std::iter::once(pass_name()).chain(ours.iter().map(|id| credential(*id)));
    for name in names {
        secret::forget(&name).map_err(|e| words::say!("Windows nie usunął logowania: {}", "Windows did not remove the sign-in: {}", e.message()))?;
    }
    let account = state.google.account.lock().unwrap().take();
    state.boards.lock().unwrap().retain(|id, _| !ours.contains(id));
    let saved = store.update(|config| config.calendars.retain(|entry| !ours.contains(&entry.id))).map(drop);
    Ok((account, saved))
}

#[cfg(test)]
mod tests {
    use super::{super::Tone, *};
    use ::calendar::google::Pass;
    use std::path::PathBuf;

    /// Tak zapisuje je Google Cloud.
    const CLIENT: &str = r#"{"installed":{"client_id":"12-ab.apps.googleusercontent.com","client_secret":"tajne"}}"#;

    /// Skrót z „ada@example.org”.
    const ADA: &str = "z-AN3kbvlCYB_6-54oJegChYtGDlhrgwWzRMHrgmNX0";

    fn listed(id: &str, name: &str) -> Listed {
        let place = Place::read(&if id.contains('@') { format!("google-main:{id}") } else { format!("google:{id}") }).unwrap();
        Listed { place, name: (!name.is_empty()).then(|| name.into()) }
    }

    fn account(whose: &str) -> Arc<Account> {
        Arc::new(Account::new(Pass::read(&format!("{whose} 1//stala-przepustka")).unwrap()))
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("dockyard-google-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn the_file_is_looked_for_every_time() {
        let folder = folder("klient");
        assert_eq!(client(&folder).is_some(), option_env!("DOCKYARD_GOOGLE_CLIENT").is_some());
        fs::write(folder.join(FILE), CLIENT).unwrap();
        assert!(client(&folder) == Client::from_file(CLIENT.as_bytes()));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn after_signing_in_the_list_grows_only_as_far_as_it_may() {
        let many = || (0..5).map(|id| listed(&format!("k{id}"), "")).collect::<Vec<_>>();
        let short = |plan: Plan| (plan.gone, plan.new.len(), plan.left);
        assert_eq!(short(plan(vec![], 0, false, many())), (vec![], 5, 0));
        assert_eq!(short(plan(vec![], 6, false, many())), (vec![], 2, 3));
        assert_eq!(short(plan(vec![], MOST, false, many())), (vec![], 0, 5));
        assert_eq!(short(plan(vec![2, 3], 5, true, many())), (vec![], 0, 0), "to samo konto niczego nie zmienia");
        assert_eq!(short(plan(vec![2, 3], 5, false, many())), (vec![2, 3], 3, 2), "inne zastępuje poprzednie");
        assert_eq!(short(plan(vec![], 1, true, many())), (vec![], 5, 0), "wszystkie były już odłączone");
    }

    #[test]
    fn an_email_does_not_become_a_name_in_the_settings() {
        let kept = [Entry { id: 1, name: "Dom".into(), color: Tone::Accent, on: true }];
        let new = entries(&kept, &[listed("ada@example.org", "ada@example.org"), listed("praca", " Praca\n"), listed("x", "")]);
        let entry = |id, name: &str, color| Entry { id, name: name.into(), color, on: true };
        assert_eq!(new, [entry(2, "", Tone::Teal), entry(3, "Praca", Tone::Amber), entry(4, "", Tone::Violet)]);
    }

    #[test]
    fn every_failure_has_words_and_none_says_too_much() {
        let partly = |list, events| Why::No(No::Partly { list, events });
        for one in [partly(true, true), partly(true, false), partly(false, true)] {
            assert_eq!((why(&one).contains("lista kalendarzy"), why(&one).contains("wydarzenia")), (one != partly(false, true), one != partly(true, false)));
        }
        for trouble in [Trouble::Away, Trouble::Gone, Trouble::Unclear, Trouble::TooBig, Trouble::SignedOut, Trouble::Stranger, Trouble::TurnedOff] {
            assert!(!why(&Why::No(No::Trouble(trouble))).is_empty() && !sorry(trouble, true).is_empty());
        }
    }

    /// Cała droga na prawdziwym Menedżerze poświadczeń, ale pod nazwami dla testów (`credential`, `pass_name`).
    #[test]
    fn signing_in_out_and_in_again() {
        let folder = folder("konto");
        let store = Store::open(folder.clone());
        let school = Entry { id: 1, name: "Szkoła".into(), color: Tone::Pink, on: true };
        store.update(|config| config.calendars = vec![school.clone()]).unwrap();
        let state = Calendars::empty();
        state.boards.lock().unwrap().insert(1, Board::of(Source::Link(::calendar::Link::new("https://example.org/a.ics").unwrap())));
        let list = || store.peek(|config| config.calendars.iter().map(|entry| (entry.id, entry.name.clone())).collect::<Vec<_>>());
        let found = || vec![listed("ada@example.org", "ada@example.org"), listed("praca", "Praca")];
        let go = AtomicBool::new(false);

        assert!(!state.google.offered(&store));
        assert_eq!(state.google.seen(&store, false), Seen { ready: false, account: None, step: None, trouble: None, left: 0 });
        assert_eq!(settle(&store, &state, &AtomicBool::new(true), &account(ADA), found()), Err(Why::No(No::Cancelled)));
        assert!(list().len() == 1 && secret::read_pass(&pass_name()).is_none(), "przerwane niczego nie zapisuje");

        assert_eq!(settle(&store, &state, &go, &account(ADA), found()), Ok(0));
        assert_eq!(list(), [(1, "Szkoła".into()), (2, String::new()), (3, "Praca".into())]);
        assert!(state.google.works() && state.of_google() == [2, 3]);
        assert!(secret::read_pass(&pass_name()) == Some(account(ADA).pass.clone()));
        assert_eq!(secret::read(&credential(3)), Some(Source::Google(listed("praca", "").place)));
        let saved = fs::read_to_string(folder.join("config.json")).unwrap();
        assert!(!saved.contains('@') && !saved.contains("przepustka") && !saved.to_lowercase().contains("google"), "{saved}");

        // To samo konto jeszcze raz: nazwy i odłączone kalendarze zostają tak, jak są, a kłopot znika.
        store.update(|config| config.calendars[2].name = "Biuro".into()).unwrap();
        state.boards.lock().unwrap().get_mut(&3).unwrap().take(Err(Trouble::SignedOut));
        assert_eq!(state.boards.lock().unwrap()[&3].until(true), None);
        assert_eq!(settle(&store, &state, &go, &account(ADA), [found(), vec![listed("nowy", "Nowy")]].concat()), Ok(0));
        assert_eq!(list(), [(1, "Szkoła".into()), (2, String::new()), (3, "Biuro".into())]);
        assert_eq!(state.boards.lock().unwrap()[&3].until(true), Some(Duration::ZERO));
        // Tak samo, gdy samo logowanie zniknęło z Windows.
        *state.google.account.lock().unwrap() = None;
        assert_eq!((settle(&store, &state, &go, &account(ADA), found()), list().len(), list()[2].1.as_str()), (Ok(0), 3, "Biuro"));

        // Ustawień nie da się zapisać: wszystko zostaje, jak było, także pod numerami, które miały dostać nowe kalendarze.
        let kept = || (list(), state.of_google(), [2, 3, 4].map(|id| secret::read(&credential(id))), secret::read_pass(&pass_name()).map(|pass| pass.is_of(&account(ADA).pass)));
        let lost = Source::Link(::calendar::Link::new("https://example.org/zapomniany.ics").unwrap());
        secret::write(&credential(4), &lost).unwrap();
        let before = kept();
        let (config, aside) = (folder.join("config.json"), folder.join("na-bok.json"));
        fs::rename(&config, &aside).unwrap();
        fs::create_dir(&config).unwrap();
        let other = || ["ola@example.org", "b", "c"].map(|id| listed(id, "")).to_vec();
        assert!(matches!(settle(&store, &state, &go, &account("ola"), other()), Err(Why::Settings(_))));
        assert_eq!(kept(), before);
        assert!(before.2[2] == Some(lost) && before.3 == Some(true));
        fs::remove_dir(&config).unwrap();
        fs::rename(&aside, &config).unwrap();
        secret::forget(&credential(4)).unwrap();

        // Inne konto: poprzednie kalendarze znikają razem z tym, co pamiętał o nich Windows.
        assert_eq!(settle(&store, &state, &go, &account("ola"), vec![listed("ola@example.org", "")]), Ok(0));
        assert_eq!((list(), state.of_google()), (vec![(1, "Szkoła".into()), (2, String::new())], vec![2]));
        assert_eq!((secret::read(&credential(2)), secret::read(&credential(3))), (Some(Source::Google(listed("ola@example.org", "").place)), None));

        // Samo logowanie usunięte w Windows wygląda jak wylogowanie przez Google.
        let stand = |account: Option<Arc<Account>>, some| {
            *state.google.account.lock().unwrap() = account;
            state.google.seen(&store, some).account
        };
        assert_eq!((stand(None, true), stand(Some(account("ola")), true)), (Some(Stand::Out), Some(Stand::In)));

        let begun = Arc::new(AtomicBool::new(false));
        state.google.course.lock().unwrap().stop = Some(begun.clone());
        assert!(matches!(leave(&store, &state), Ok((Some(_), Ok(())))));
        assert!(begun.load(SeqCst), "zaczęte logowanie też się kończy");
        assert_eq!((list(), state.of_google(), state.google.works()), (vec![(1, "Szkoła".into())], vec![], false));
        assert!(secret::read_pass(&pass_name()).is_none() && secret::read(&credential(2)).is_none());
        assert_eq!(store.peek(|config| config.calendars[0].clone()), school);
        assert!(matches!(leave(&store, &state), Ok((None, Ok(())))), "drugi raz nie szkodzi");
        fs::remove_dir_all(folder).unwrap();
    }

    /// Tak czyta to ui/center-calendars.js.
    #[test]
    fn the_page_knows_these_words() {
        let seen = Seen { ready: true, account: Some(Stand::Out), step: Some(Step::Browser), trouble: None, left: 2 };
        assert_eq!(serde_json::to_value(&seen).unwrap(), serde_json::json!({ "ready": true, "account": "out", "step": "browser", "trouble": null, "left": 2 }));
        let page = include_str!("../../ui/center-calendars.js");
        for word in ["\"in\"", "\"out\"", "\"browser\"", "calendars_sign_in", "calendars_sign_in_cancel", "calendars_sign_out"] {
            assert!(page.contains(word), "{word}");
        }
    }
}
