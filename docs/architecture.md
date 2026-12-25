# How Dockyard is built

For anyone who wants to look inside. For a short introduction, see the [README](../README.md).

The interface, the code comments and the script names are in Polish. The names of the interface parts below are translated, with the original in brackets where it helps.

## What it does

- **Bar and shelf**: open programs with window previews, and shortcuts dragged straight from the desktop.
- **Pop-ups**: Start, search, calendar, hidden icons.
- **Control center**: network, volume, microphone and brightness. The mouse wheel over the network and sound icons changes
  the volume without opening anything, and over the music widget it turns down only the player.
- **Widgets**: weather, music, changes from GitHub, system load and temperatures.
- **GitHub in a pop-up**: code, pull requests with file diffs, issues, checks with logs and releases, without a browser. A button in the corner opens the same place in a large window.
- **Dockyard Center** (Centrum Dockyard): in Overlays (Nakładki) and Widgets (Widgety) you can turn each of these parts on and off on a live preview of the desktop.
  Fans (Wentylatory) shows graphics card readings and can drive its fans along your own curves (NVIDIA only for now, off by default).
  A second switch reads temperatures and speeds from the motherboard and processor, and lets you take selected fan and pump headers
  over from the BIOS (Nuvoton chips). It needs the [PawnIO](https://pawnio.eu) driver.
  Program holds the rest: the assistant, autostart and updates. Weather and music settings live in Widgets. A new section is one entry in `SECTIONS`
  in `ui/center.js`.
- **Assistant**: talk to the computer and control it by voice or text. It asks for permission before serious steps.

## Building

You need Windows 11, Rust and Visual Studio Build Tools (C++).

```powershell
cargo build --release
.\target\release\dockyard.exe
```

Right-clicking the bar opens a menu with Dockyard Center in it. Starting the program again opens it too,
so you can reach it even with the bar and the shelf turned off. “Zamknij Dockyard” quits the program. After a crash
the Windows taskbar comes back on its own: a second, tiny process takes care of that.

```powershell
cargo test --workspace
```

Tests that touch real windows, accounts or the microphone are marked `#[ignore]` and have to be run separately.

## Releases and updates

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File narzedzia\wydaj.ps1 -Wersja 0.3.0 -Sprawdz
powershell -NoProfile -ExecutionPolicy Bypass -File narzedzia\wydaj.ps1 -Wersja 0.3.0
```

The first command only says what would happen. The second one needs a clean `main` that matches GitHub. It raises the version number, runs
the tests, builds the program and publishes a release with `Dockyard.exe`.

The release notes come from `docs/releases/<version>.md`, which has to exist first. The English part goes on top, and the Polish part
under `## Po polsku`. GitHub shows both, and Dockyard Center shows only the Polish one.

A running Dockyard checks for releases shortly after it starts, every 12 hours and when you open Dockyard Center. When there is a newer version,
a dot appears in the menu and an update button (“Zaktualizuj”) in the Program section. Only a click downloads the file. Dockyard then compares it with the checksum
from GitHub, tries to run it and swaps it in. The program restarts, and if anything goes wrong the previous version stays.

## Where things are

| Folder | Contents |
|---|---|
| `src` | the program: windows, bar, shelf, pop-ups, widgets |
| `ui` | the look: HTML, CSS and JavaScript without a framework; colours are in `ui/theme.css` |
| `crates/desktop` | reading the screen and controlling windows for the assistant, risk assessment and permissions |
| `crates/link` | the MCP server (`Dockyard.exe --mcp`) through which other applications can take control |
| `crates/chat`, `crates/codex` | conversation through Claude Code and through Codex |
| `crates/voice` | listening and speaking on the computer, without the internet |
| `crates/controls` | volume, brightness, Wi-Fi, Bluetooth, music, system load |
| `crates/fans` | fans: curves, safeguards and the service that changes speeds |
| `crates/board` | motherboard and processor through PawnIO: readings and header speeds; partly MPL-2.0, with LGPL-2.1 modules in `modules` |
| `crates/pipe` | a named pipe between two Dockyard processes |
| `crates/github` | changes and repository contents, read-only, through the `gh` program |
| `narzedzia` | tools: page previews without running the program, swapping the running program, releases, measurements |
| `docs` | this description, [fan control](fans.md), release notes and images for the README |
| `LICENSES` | licences of third-party parts, summed up in [THIRD-PARTY.md](../THIRD-PARTY.md) |

Working rules, pitfalls and the list of things not yet checked on real hardware are in [AGENTS.md](../AGENTS.md).

After changing dependencies, run `node narzedzia\licencje.mjs` to refresh `LICENSES/rust-crates.txt`.

## Keeping it light

The whole program uses one page process for all windows, about 200 MB. The fan service runs only while fan control or motherboard readings are on. A new feature adds a few megabytes if it follows these rules:

- Windows are created with `page::window`. Otherwise each one gets its own process, another 25–45 MB.
- A pop-up opened from the bar is added to `Popup`, and then it goes to sleep on its own when hidden.
- Anything that moves all day goes through `ui/pace.js`. A plain endless CSS animation redraws on every screen refresh.
- Events for one window are sent with `emit_to`, and the page listens under its own label. `emit` wakes up every window.
- The files in `ui` are not minified. They are compressed inside the program anyway, and the gain is about 27 KB out of 7 MB. Measured on 25 December 2026.

## Settings

They are in `%APPDATA%\app.polka.launcher\config.json`. The folder keeps the program's former name so that nobody lost their settings
or signed-in accounts after the change to Dockyard. The `polka:muzyka` identifier in saved shortcuts stays for the same reason.
