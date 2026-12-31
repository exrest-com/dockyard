//! Wybrany styl w działającym programie: rozsyła go widokom i wykonuje polecenia z centrum.

use crate::{
    agent::Agent,
    agent_sign,
    config::{Config, Store},
    files, keys, launchpad, pins, popups, shell,
    start_icon::Sign,
    style::{Choice, Edge, Files, Shelf, Side, State, Style},
    taskbar::Taskbar,
    Reply,
};
use serde::Serialize;
use std::{
    sync::{
        atomic::{AtomicU32, Ordering::SeqCst},
        Arc,
    },
    thread,
    time::Duration,
};
use crate::events::Emitter;
use tauri::{async_runtime::spawn_blocking, AppHandle, Manager};

/// To, co dostaje każdy widok.
#[derive(Clone, Serialize)]
pub struct Look {
    style: Style,
    docked: bool,
    /// Czy programy otwiera Launchpad.
    launchpad: bool,
    /// Wygląd okna Pliki.
    explorer: Files,
    /// Znak na przycisku Start.
    sign: Sign,
    /// Znak asystenta.
    agent: agent_sign::Mark,
    /// Obrazek, który może stać zamiast rysunku.
    agent_picture: agent_sign::Picture,
    /// Numer zmiany układu, przy której pasek i dok zjeżdżają z ekranu i wracają w nowym miejscu; 0 to zmiana od razu.
    shift: u32,
}

/// Tyle pasek i dok zjeżdżają z ekranu, zanim ruszą ich okna. Tyle samo jest w `face::dock::shift` i `face::panel::steps`.
pub const LEAVE: Duration = Duration::from_millis(180);

/// Czy dok naprawdę trzyma otwarte programy. Bez własnego paska zostają na windowsowym.
fn docked(config: &Config) -> bool {
    config.replace_taskbar && config.parts.shelf && config.look.style().dock.apps
}

/// Przy której krawędzi stoi dok. Zwykła półka jest zawsze na dole, cokolwiek mówi styl; tak samo liczy `face::look`.
pub fn side(config: &Config) -> Side {
    if docked(config) { config.look.style().dock.side } else { Side::Bottom }
}

/// Czy na dole ekranu stoi coś naszego, gdy pasek jest u góry: dok albo zwykła półka.
pub fn stands_below(config: &Config) -> bool {
    config.parts.shelf && side(config) == Side::Bottom
}

/// Styl dla widoków. Bez naszego paska okienka otwierają się nad paskiem Windows i nie mają z czego wyrastać.
fn shown(config: &Config) -> Style {
    let mut style = config.look.style().clone();
    if !config.replace_taskbar {
        (style.bar.edge, style.bar.island) = (Edge::Bottom, false);
    }
    style
}

pub fn look(app: AppHandle) -> Look {
    app.state::<Store>().peek(|config| {
        let style = shown(config);
        Look { docked: docked(config), launchpad: launchpad::shown(config), explorer: style.explorer(), sign: config.start_sign, agent: config.agent_sign, agent_picture: config.agent_picture.clone(), style, shift: 0 }
    })
}

/// Sama zmiana w widokach, bez ruszania okien i klawiszy.
pub fn repaint(app: &AppHandle) {
    let _ = app.emit("look", look(app.clone()));
}

/// Mówi widokom, jak mają teraz wyglądać.
pub fn announce(app: &AppHandle) {
    tell(app, 0);
}

fn tell(app: &AppHandle, shift: u32) {
    let _ = app.emit("look", Look { shift, ..look(app.clone()) });
    let _ = app.emit("items", pins::list(app)); // ikona Launchpada jest na półce tylko w stylu, który go ma
    keys::settle(app);
    popups::prepare(app);
    follow_bar(app, if shift > 0 { LEAVE + Duration::from_millis(80) } else { Duration::from_millis(350) });
}

/// Czy pasek albo dok staje gdzie indziej lub z czego innego się składa. Takiej zmiany nie da się pokazać w miejscu.
fn rebuilds(config: &Config, next: &Choice) -> bool {
    let shape = |config: &Config| {
        let bar = &config.look.style().bar;
        (bar.edge, bar.look, bar.island, docked(config), side(config))
    };
    config.replace_taskbar && shape(config) != shape(&Config { look: next.clone(), ..config.clone() })
}

/// Pasek mógł przejść na drugą stronę ekranu, więc okno asystenta i karteczki agentów idą za nim. Chwilę później,
/// bo najpierw musi ruszyć sam pasek; przy przeciąganiu suwaka liczy się tylko ostatnia zmiana.
fn follow_bar(app: &AppHandle, delay: Duration) {
    static LAST: AtomicU32 = AtomicU32::new(0);
    let mine = LAST.fetch_add(1, SeqCst) + 1;
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(delay);
        if LAST.load(SeqCst) == mine {
            app.state::<Arc<Agent>>().settle();
            crate::openbot::notice::stand(&app);
        }
    });
}

pub fn shelf(app: &AppHandle) -> Shelf {
    Shelf(app.state::<Store>().folder().join("styles"))
}

pub fn choose(app: &AppHandle, choice: Choice) -> Reply<()> {
    let (store, bar) = (app.state::<Store>(), app.state::<Taskbar>());
    // Pasek zatrzymujemy przed zapisem, a czas na zjazd liczymy dopiero po nim, bo zapis na zajętym dysku trwa.
    let shift = if store.peek(|config| rebuilds(config, &choice)) { bar.hold() } else { 0 };
    let saved = store.update(|config| config.look = choice);
    if shift > 0 {
        bar.depart(shift, if saved.is_ok() { LEAVE } else { Duration::ZERO });
    }
    saved?;
    tell(app, shift);
    Ok(())
}

/// Zdejmuje z limitów szerokość ustawioną w stylu, żeby zajęły tyle, ile potrzebuje wybrany wygląd.
pub fn free_limits(app: &AppHandle) -> Reply<()> {
    let choice = current(app);
    let mut style = choice.style().clone();
    if style.widths.limits.take().is_none() {
        return Ok(());
    }
    choose(app, choice.changed(style))
}

fn state(app: &AppHandle) -> State {
    let config = app.state::<Store>().get();
    shelf(app).state(&config.look, docked(&config))
}

/// Czyta pliki, więc poza wątkiem okien; po zmianie zwraca od razu nowy stan.
async fn done(app: AppHandle, change: impl FnOnce(&AppHandle) -> Reply<()> + Send + 'static) -> Reply<State> {
    let work = move || change(&app).map(|()| state(&app));
    spawn_blocking(work).await.map_err(|e| e.to_string())?
}

fn current(app: &AppHandle) -> Choice {
    app.state::<Store>().peek(|config| config.look.clone())
}

pub async fn styles_state(app: AppHandle) -> Reply<State> {
    done(app, |_| Ok(())).await
}

pub async fn styles_use(app: AppHandle, id: String) -> Reply<State> {
    done(app, move |app| choose(app, shelf(app).find(&id)?)).await
}

pub async fn styles_change(app: AppHandle, style: Style) -> Reply<State> {
    done(app, move |app| choose(app, current(app).changed(style))).await
}

pub async fn styles_save(app: AppHandle, name: String) -> Reply<State> {
    done(app, move |app| choose(app, shelf(app).save(&current(app), &name)?)).await
}

pub async fn styles_remove(app: AppHandle, id: String) -> Reply<State> {
    done(app, move |app| shelf(app).remove(&id)).await
}

pub async fn styles_folder(app: AppHandle) -> Reply<()> {
    let folder = shelf(&app).0;
    let open = move || {
        std::fs::create_dir_all(&folder).map_err(|e| words::say!("Nie udało się utworzyć folderu: {e}", "The folder could not be created: {e}"))?;
        let folder = folder.to_string_lossy();
        if files::take(&app, &folder)? {
            return Ok(());
        }
        shell::launch(&folder).map_err(|e| e.message())
    };
    spawn_blocking(open).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::Look as Glass;

    /// Każdy wbudowany styl trafia do naszych okien w całości.
    #[test]
    fn our_own_windows_read_the_whole_look() {
        for text in [include_str!("../styles/dockyard.json"), include_str!("../styles/macos.json"), include_str!("../styles/island.json")] {
            let style = crate::style::parse(text).unwrap();
            let told = serde_json::to_value(Look { style: style.clone(), docked: true, launchpad: true, explorer: Files::Tiles, sign: Sign::default(), agent: Default::default(), agent_picture: Default::default(), shift: 7 }).unwrap();
            let heard: face::look::Look = serde_json::from_value(told).unwrap();
            assert_eq!((heard.shift, heard.docked, heard.style.bar.height, heard.style.dock.icon), (7, true, style.bar.height as f32, style.dock.icon as f32));
        }
    }

    #[test]
    fn without_our_bar_nothing_grows_from_a_pill() {
        let mut style = Choice::default().style().clone();
        (style.bar.edge, style.bar.look, style.bar.island) = (Edge::Top, Glass::Strip, true);
        let mut config = Config { look: Choice::default().changed(style), replace_taskbar: true, ..Config::default() };
        assert!(shown(&config).bar.island && shown(&config).bar.edge == Edge::Top);
        config.replace_taskbar = false;
        assert!(!shown(&config).bar.island && shown(&config).bar.edge == Edge::Bottom);
    }

    #[test]
    fn only_a_new_shape_leaves_the_screen() {
        let mut config = Config::default();
        let with = |change: fn(&mut Style)| {
            let mut style = Choice::default().style().clone();
            change(&mut style);
            Choice::default().changed(style)
        };
        assert!(!rebuilds(&config, &with(|_| ())));
        assert!(!rebuilds(&config, &with(|style| style.bar.height = 40.0))); // suwak ma działać od razu
        assert!(rebuilds(&config, &with(|style| style.bar.edge = Edge::Top)));
        assert!(rebuilds(&config, &with(|style| style.bar.look = Glass::Strip)));
        let strip = Config { look: with(|style| (style.bar.edge, style.bar.look) = (Edge::Top, Glass::Strip)), ..Config::default() };
        assert!(rebuilds(&strip, &with(|style| (style.bar.edge, style.bar.look, style.bar.island) = (Edge::Top, Glass::Strip, true))));

        let dock = |side: Side| {
            let mut style = Choice::default().style().clone();
            (style.bar.edge, style.dock.apps, style.dock.side) = (Edge::Top, true, side);
            Choice::default().changed(style)
        };
        let docks = |side| Config { look: dock(side), ..Config::default() };
        assert!(rebuilds(&docks(Side::Bottom), &dock(Side::Left)));
        assert!(rebuilds(&docks(Side::Left), &dock(Side::Right)));
        assert!(!rebuilds(&docks(Side::Right), &dock(Side::Right)));
        // Bez półki doku nie ma, więc nie ma też co przenosić, a komunikaty pokazuje zwykła półka na dole.
        let mut hidden = docks(Side::Right);
        hidden.parts.shelf = false;
        assert!(stands_below(&docks(Side::Bottom)) && stands_below(&Config::default()) && !stands_below(&docks(Side::Left)) && !stands_below(&hidden));
        assert!(side(&docks(Side::Right)) == Side::Right && side(&hidden) == Side::Bottom && !rebuilds(&hidden, &dock(Side::Left)));

        config.replace_taskbar = false; // naszego paska nie ma, więc nie ma co zjeżdżać
        assert!(!rebuilds(&config, &with(|style| style.bar.edge = Edge::Top)));
    }
}
