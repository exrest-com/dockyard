//! Pobieranie pliku przez osobny proces. Ten sam program uruchomiony z argumentami `gh` udaje `gh`,
//! a sposób zachowania wybiera ostatnia część adresu.

use github::{Bounds, Gh, Login, Trouble};
use std::{
    env, fs,
    io::{stdout, Write},
    path::PathBuf,
    process::exit,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    thread::sleep,
    time::{Duration, Instant},
};

const SIZE: usize = 300_000;

type Test = fn(&Try);

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "api") {
        return fake(args.last().unwrap());
    }
    if args.first().is_some_and(|arg| arg == "auth") {
        return accounts(&args[1..]);
    }
    // `Gh::find` szuka po PATH, więc dostaje folder, w którym jest tylko nasza kopia.
    let folder = PathBuf::from(env::var("LOCALAPPDATA").unwrap()).join(format!("dockyard-gh-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    fs::copy(env::current_exe().unwrap(), folder.join("gh.exe")).unwrap();
    env::set_var("PATH", &folder);
    let result = std::panic::catch_unwind(|| {
        let tests: [(&str, Test); 8] = [
            ("saves_the_whole_file", saves_the_whole_file),
            ("tells_why_it_failed", tells_why_it_failed),
            ("does_not_wait_forever", does_not_wait_forever),
            ("stops_when_told", stops_when_told),
            ("does_not_take_more_than_promised", does_not_take_more_than_promised),
            ("accounts_are_listed_and_switched", accounts_are_listed_and_switched),
            ("signing_in_shows_the_code_and_waits", signing_in_shows_the_code_and_waits),
            ("signing_in_can_be_stopped", signing_in_can_be_stopped),
        ];
        for (name, test) in tests {
            test(&Try { gh: Gh::find().unwrap(), file: folder.join("plik") });
            println!("test {name} ... ok");
        }
    });
    // Windows zwalnia plik chwilę po końcu programu.
    let gone = (0..50).any(|_| fs::remove_dir_all(&folder).is_ok() || { sleep(Duration::from_millis(100)); false });
    assert!(gone && result.is_ok());
}

/* ---- udawane gh ---- */

fn fake(path: &str) {
    let give = |count: usize| stdout().write_all(&bytes()[..count]).and_then(|()| stdout().flush());
    match path.rsplit('/').next().unwrap() {
        "dobry" => give(SIZE).unwrap(),
        "zerwany" => {
            give(SIZE / 2).unwrap();
            eprintln!("unexpected EOF");
            exit(1);
        }
        "brak" => {
            println!("{{\"message\":\"Not Found\"}}");
            eprintln!("gh: Not Found (HTTP 404)");
            exit(1);
        }
        "obcy" => {
            eprintln!("To get started with GitHub CLI, please run:  gh auth login");
            exit(4);
        }
        "cichy" => {
            give(1000).unwrap();
            sleep(Duration::from_secs(30));
        }
        "bez-konca" => while give(SIZE).is_ok() {},
        other => panic!("{other}"),
    }
}

/// Zachowanie logowania wybiera zmienna, bo argumenty są zawsze te same.
fn accounts(args: &[String]) {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["status", "--json", "hosts"] => println!(r#"{{"hosts":{{"github.com":[{{"login":"ada","active":true,"state":"success"}},{{"login":"ewa","active":false,"state":"error"}}]}}}}"#),
        ["switch", "--hostname", "github.com", "--user", "ewa"] => {}
        ["switch", ..] => {
            eprintln!("no accounts matched that criteria");
            exit(1);
        }
        ["login", ..] => {
            assert!(env::var_os("GH_PROMPT_DISABLED").is_some());
            eprintln!("\n! First copy your one-time code: AB12-CD34\nOpen this URL to continue in your web browser: https://github.com/login/device");
            std::io::stderr().write_all(b"\xb9\xea\n").unwrap(); // nie każda linia musi być w UTF-8
            match env::var("FAKE_LOGIN").unwrap().as_str() {
                "dobre" => sleep(Duration::from_millis(300)),
                "odmowa" => {
                    eprintln!("failed to authenticate via web browser: access_denied");
                    exit(1);
                }
                _ => sleep(Duration::from_secs(30)),
            }
        }
        _ => panic!("{args:?}"),
    }
}

fn bytes() -> Vec<u8> {
    (0..SIZE).map(|i| (i % 251) as u8).collect()
}

/* ---- testy ---- */

struct Try {
    gh: Gh,
    file: PathBuf,
}

impl Try {
    fn save(&self, what: &str, seen: &mut dyn FnMut(u64) -> bool) -> Result<u64, Trouble> {
        let bounds = Bounds { size: SIZE as u64, silence: Duration::from_millis(700), whole: Duration::from_secs(20) };
        let result = self.gh.save(&format!("repos/firma/panel/releases/assets/{what}"), fs::File::create(&self.file).unwrap(), bounds, seen);
        fs::rename(&self.file, self.file.with_extension("wolny")).expect("plik powinien być już zamknięty");
        fs::rename(self.file.with_extension("wolny"), &self.file).unwrap();
        result
    }
}

fn saves_the_whole_file(one: &Try) {
    let mut last = 0;
    let result = one.save("dobry", &mut |done| {
        assert!(done >= last);
        last = done;
        true
    });
    assert_eq!(result, Ok(SIZE as u64));
    assert!(fs::read(&one.file).unwrap() == bytes());
}

fn tells_why_it_failed(one: &Try) {
    assert_eq!(one.save("zerwany", &mut |_| true), Err(Trouble::Offline));
    assert_eq!(one.save("obcy", &mut |_| true), Err(Trouble::SignedOut));
    assert!(matches!(one.save("brak", &mut |_| true), Err(Trouble::Other(_))));
}

fn does_not_wait_forever(one: &Try) {
    let since = Instant::now();
    assert_eq!(one.save("cichy", &mut |_| true), Err(Trouble::Offline));
    assert!(since.elapsed() < Duration::from_secs(10));
}

fn stops_when_told(one: &Try) {
    let since = Instant::now();
    let result = one.save("cichy", &mut |done| done == 0);
    assert_eq!(result, Err(Trouble::Other("Pobieranie przerwane.".into())));
    assert!(since.elapsed() < Duration::from_secs(10));
}

fn does_not_take_more_than_promised(one: &Try) {
    assert!(matches!(one.save("bez-konca", &mut |_| true), Err(Trouble::Other(_))));
    assert!(fs::metadata(&one.file).unwrap().len() <= SIZE as u64);
}

fn accounts_are_listed_and_switched(one: &Try) {
    let want = |login: &str, active, fine| Login { login: login.into(), active, fine };
    assert_eq!(one.gh.logins(), Ok(vec![want("ada", true, true), want("ewa", false, false)]));
    assert_eq!(one.gh.switch("ewa"), Ok(()));
    assert_eq!(one.gh.switch("ola"), Err(Trouble::Other("Nie udało się zmienić konta: no accounts matched that criteria".into())));
    assert!(one.gh.switch("--help").is_err());
}

fn signing_in_shows_the_code_and_waits(one: &Try) {
    let mut codes = Vec::new();
    env::set_var("FAKE_LOGIN", "dobre");
    assert_eq!(one.gh.sign_in(&AtomicBool::new(false), &mut |code| codes.push(code)), Ok(true));
    assert_eq!(codes, ["AB12-CD34"]);
    env::set_var("FAKE_LOGIN", "odmowa");
    assert_eq!(one.gh.sign_in(&AtomicBool::new(false), &mut |_| ()), Err(Trouble::Other("Logowanie zostało odrzucone na stronie GitHuba.".into())));
}

fn signing_in_can_be_stopped(one: &Try) {
    env::set_var("FAKE_LOGIN", "czeka");
    let (since, stop) = (Instant::now(), AtomicBool::new(false));
    assert_eq!(one.gh.sign_in(&stop, &mut |_| stop.store(true, Relaxed)), Ok(false));
    assert!(since.elapsed() < Duration::from_secs(5));
}
