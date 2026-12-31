# How Dockyard is built

For anyone who wants to look inside. For a short introduction, see the [README](../README.md).

The interface is in English and Polish, and the code comments are in Polish.

## What it does

- **Bar and shelf**: open programs with window previews, and shortcuts dragged straight from the desktop. Separators split the shelf into groups, and the Recycle Bin stands at its right end.
- **Pop-ups**: Start, search, calendar, notifications, hidden icons. The Windows key opens our Start, or Launchpad where the style has it.
  With a connected calendar (from a Google account or any other with an iCal address) the one under the clock also shows the events: dots under the days and a list under the month.
- **Launchpad**: every program on the whole screen, in pages and folders. It belongs to styles like macOS; the dock stays above it. The size of the icons and the number of columns
  and rows are set in Launchpad itself (the button next to the search field, or a right click on an empty place) and in Dockyard Center.
- **Files** (Pliki): our own file window, with tiles in the Dockyard style and columns in the macOS style. Windows itself copies, moves and asks about conflicts,
  and deleting always means the Recycle Bin, which can be emptied there. Windows Explorer stays, and other programs still open it.
- **Control center** (Centrum sterowania): network, Bluetooth, volume, microphone, brightness and volume of each program, each with its number in percent, in two looks that change with the style. The player is only on the bar. The mouse wheel over the network and sound icons changes
  the volume without opening anything, and over the music widget or the cover in its pop-up it turns down only the player.
- **Widgets**: weather, music, changes from GitHub, system load and temperatures, and how much of the limits of Claude, Codex and Gemini is left, and what the agents of OpenBot do next (both off by default).
- **GitHub in a pop-up**: code, pull requests with file diffs, issues, checks with logs and releases, without a browser. A button in the corner opens the same place in a large window.
  On the left there is every organization of the account, others can be added, and each has its pinned repositories under it. The order of both is changed by dragging or with Alt and the arrow keys (`crates/face/src/github/side.rs`), and an organization can be folded. The account at the bottom can be changed, and a new one signs in with a code.
- **Styles**: the bar at the bottom with a shelf, a thin bar at the top with a dock, as in macOS, or a pill at the top that grows into what is clicked. Order, widths and colours can be changed on the preview,
  and a style is one file that can be shared. See [styles.md](styles.md). The picture on the Start button is chosen separately: one of ours or any picture from the disk.
- **Dockyard Center**: in Overlays and Widgets you can turn each of these parts on and off on a live preview of the desktop. Under it is a row of tiles, and each opens a page of its own with the switch and the settings of that part (`crates/face/src/center/pages.rs`).
  Connections (Połączenia) has the same tiles for what Dockyard gets from elsewhere: calendars, and OpenBot, GitHub, the AI accounts and the player, which say how they are and lead to their pages in Widgets.
  Fans (Wentylatory) opens on temperatures and one tile per fan: its revolutions and who steers it. A tile opens that fan alone, with its curve as a chart and as exact numbers.
  Dockyard can drive the fans of the graphics card along these curves (NVIDIA only for now, off by default).
  A second switch reads temperatures and speeds from the motherboard and processor, and lets you take selected fan and pump headers
  over from the BIOS (Nuvoton chips). It needs the [PawnIO](https://pawnio.eu) driver.
  Assistant (Asystent) has all of the assistant's settings: the account, the model, the voice, when to ask for permission and other Claude apps.
  Program holds the rest: autostart and updates. Weather and music settings live in Widgets. A new section is a file in `crates/face/src/center`
  and an entry in `Chapter` (`crates/face/src/center.rs`). It is an ordinary window, which can stay open and be made larger, not a pop-up.
- **Assistant**: talk to the computer and control it by voice or text. It sets the sound, brightness, network and theme, manages files, windows and programs, and uses other programs the way a person does. It asks for permission before serious steps.

## Building

You need Windows 11, Rust and Visual Studio Build Tools (C++).

```powershell
cargo build --release
.\target\release\dockyard.exe
```

Right-clicking the bar opens a menu with Dockyard Center in it. Starting the program again opens it too,
so you can reach it even with the bar and the shelf turned off. “Close Dockyard” closes the program. After a crash
the Windows taskbar comes back on its own: a second, tiny process takes care of that.

```powershell
cargo test --workspace
```

Tests that touch real windows, accounts or the microphone are marked `#[ignore]` and have to be run separately.

The same tests check how the views look and what a click on them does, without opening any window (`crates/canvas` and `crates/face`). GitHub runs them on every pull request (`.github/workflows/checks.yml`).

```powershell
node tools\looks.mjs
```

This draws the views with made-up data and saves them as pictures in `.preview/looks`. It runs the examples in `crates/face/examples`; `node tools\looks.mjs center files` draws only the named ones, and `PREVIEW_LANG=en` draws them in English.

Trials in real windows, off the screen and without starting Dockyard, are `#[ignore]` tests in `src/trial.rs` and `src/trial/`:

```powershell
cargo test -p dockyard -- --ignored --exact trial::bars_work_in_real_windows --nocapture
```

The others are `trial::popups_work_in_real_windows`, `trial::agent::assistant_works_in_real_windows`, `trial::agent::previews_work_in_real_windows`, `trial::agent::github_works_in_a_real_window`, `trial::windows_own::files_work_in_a_real_window` and `trial::windows_own::center_works_in_a_real_window`.
`TRIAL_STYLE` chooses `macos`, `island` or `dockyard`. Each trial also says how long opening takes, how much processor a window at rest costs and how much memory it takes, and leaves screenshots in `.preview/native`.

## Releases and updates

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\release.ps1 -Version 0.3.0 -Check
powershell -NoProfile -ExecutionPolicy Bypass -File tools\release.ps1 -Version 0.3.0
```

The first command only says what would happen. The second one needs a clean `main` that matches GitHub. It raises the version number, runs
the tests, builds the program and publishes a release with `Dockyard.exe`.

The release notes come from `docs/releases/<version>.md`, which has to exist first. `node tools\notes.mjs collect <version>` makes it out of the notes that came with each change ([changelog.d](../changelog.d/README.md)). The English part goes on top, and the Polish part
under `## Po polsku`. GitHub shows both, and Dockyard Center shows the one in its own language.

A trial version is called `0.3.0-beta`. It becomes a pre-release on GitHub, and only other trial versions update to it.

Dockyard Center shows them under “What's new”. `build.rs` puts all of `docs/releases` and `changelog.d` into the program, so the list works offline and a build made between releases tells what is new in it too. For a version that waits, the notes come from GitHub, together with those of the versions skipped on the way. After an update the Center opens on this list by itself (`welcome` in `src/update.rs`), unless something covers the whole screen.

A running Dockyard checks for releases shortly after it starts, every 12 hours and when you open Dockyard Center. When there is a newer version,
a dot appears in the menu and an “Update” button in the Program section. Only a click downloads the file. Dockyard then compares it with the checksum
from GitHub, tries to run it and swaps it in. The program restarts, and if anything goes wrong the previous version stays.

## Two languages

Both texts stand next to each other where they are used, so there are no files with translations to keep in step.

The program and its views use the same three from `crates/words`: `pick("Zamknij", "Close")`, `say!("Zapisano {name}", "Saved {name}")` and `plural`.

The choice is in the Program section of Dockyard Center (`src/language.rs`). After a change our windows draw their words anew: Dockyard Center gets a fresh view and hidden pop-ups are made again. Until someone makes it, the language is the one of Windows: Polish on a Polish one and English on any other. `node tools/words.mjs` finds texts that exist only in Polish.

## Where things are

| Folder | Contents |
|---|---|
| `src` | the program: windows, bar, shelf, pop-ups, widgets, and what joins them with the views |
| `crates/canvas` | the drawing engine: views, layout, movement, text fields, screen readers, real windows |
| `crates/face` | every view: the bar, the dock, pop-ups, Files, GitHub, the assistant and Dockyard Center; default colours are in `theme.rs`, and `look.rs` is the chosen style |
| `styles` | built-in styles, in the same format as [people's own](styles.md) |
| `crates/desktop` | reading the screen and controlling windows for the assistant, risk assessment and permissions |
| `crates/link` | the MCP server (`Dockyard.exe --mcp`) through which other applications can take control |
| `crates/agent-api` | what the parts of the assistant share, and reading what winget says |
| `crates/chat`, `crates/codex` | conversation through Claude Code and through Codex; `usage.rs`, `gemini.rs` and `crates/codex/src/limits.rs` read the limits |
| `crates/call` | the live conversation: WebRTC, Opus, the microphone and the speaker |
| `crates/voice` | listening and speaking on the computer, without the internet |
| `crates/openbot` | OpenBot: where it is, its version, and its agents with their routines, through its own command, or from a server, with an address and a key |
| `crates/calendar` | calendars from iCal addresses (getting the file, reading it, repeated events and time zones) and from Google after signing in |
| `crates/controls` | volume, brightness, Wi-Fi, Bluetooth, music, system load |
| `crates/files` | files and folders for the Files window: lists, search, copying, moving and undo through Windows, clipboard, dragging |
| `crates/fans` | fans: curves, safeguards and the service that changes speeds |
| `crates/board` | motherboard and processor through PawnIO: readings and header speeds; partly MPL-2.0, with LGPL-2.1 modules in `modules` |
| `crates/pipe` | a named pipe between two Dockyard processes |
| `crates/github` | changes and repository contents, read-only, and the accounts of the `gh` program |
| `crates/words` | the two languages |
| `tools` | tools: pictures of the views, swapping the running program, releases, measurements |
| `docs` | this description, [fan control](fans.md), release notes and images for the README |
| `LICENSES` | licences of third-party parts, summed up in [THIRD-PARTY.md](../THIRD-PARTY.md) |

Working rules, pitfalls and the list of things not yet checked on real hardware are in [AGENTS.md](../AGENTS.md).

After changing dependencies, run `node tools\licences.mjs` to refresh `LICENSES/rust-crates.txt`.

## How the interface is drawn

Dockyard draws its own windows. There is no HTML, and the only browser window is the player of YouTube Music (`src/music.rs`), which shows somebody else's website.
Tauri is still the frame of the program in Rust: the event loop, menus, state and the events between its parts.
Events go out through `src/events.rs`, from one thread and in order. With two threads at once Tauri may keep one of them until the next, and a view would show the old state.

The way from the state to the screen:

1. A view in `crates/face` holds what the program told it. It never asks the system: it gets data and gives back requests (`Act`).
2. In every frame it is a function of this state and the time that returns a tree of nodes (`crates/canvas/src/node.rs`).
3. `layout` places the nodes, `scene` turns them into layers with drawing commands and a list of places that answer.
4. Direct2D paints only the layers that changed (`gfx.rs`), and DirectComposition puts them together (`host.rs`). Moving, fading and clipping a layer costs no painting.

All our windows live on one thread of their own, which sleeps until something happens. A view asks for the next frame only while something moves, so at rest there are none.
The processor does the painting (WARP): the pictures are small and change rarely, and the driver of a graphics card alone takes tens of megabytes and keeps the card awake.
Typing, IME, the clipboard, the keyboard, dragging and screen readers (UI Automation) belong to the engine.

The program feeds the views in `src/bars.rs`, `src/popups.rs`, `src/own.rs` and the files named after what they show (`src/files.rs`, `src/center_window.rs`, `src/github_window.rs`, `src/agent/panes.rs`). `src/faces.rs` is the way to the windows thread.

A new view is a file in `crates/face/src` (start from a small one, such as `tip.rs`, or `popup.rs` for a pop-up), the data and requests it needs, and the code in `src` that opens its window and passes them on.
Check it with tests on a `Stage`, which works without a window, with an example in `crates/face/examples` for pictures (`tools\looks.mjs`) and, when it needs a real window, with a trial in `src/trial.rs`.

## Styles

A style goes one way: a file, `src/style.rs`, `src/look.rs`, the `look` event, the views.

- `src/style.rs` reads a file and brings every value within limits (`tidy`), so views never have to check anything. It knows nothing about windows.
- `src/look.rs` keeps the choice, answers Dockyard Center and sends the `look` event. A built-in style is not copied to the settings until someone changes it,
  so corrections to it reach everyone.
- `src/faces.rs` takes the style to the windows thread. `crates/face/src/theme.rs` makes colours, glass and corners out of it and the light or dark Windows theme, for all windows at once, and every window is drawn anew. The views read the layout from `crates/face/src/look.rs`.
- The field `files` chooses the look of all our own windows, not only of Files: the control center, Dockyard Center and the small parts they share (switches, sliders, choices, the glint on the glass) follow it too. The three window buttons are shared, in `crates/face/src/frame.rs`.
- The picture on the Start button belongs to the person, not to the style, so it is in the settings (`start_sign`, `src/start_icon.rs`) and travels in the same `look` event. `crates/face/src/sign.rs` draws it on the bar and on the preview.
  A person's own picture is made smaller to 96 pixels (`crates/face/src/center/start.rs`) and saved as `start.png` in the settings folder. The program checks that it is a readable PNG and never uses the original file again. We do not ship the Apple logo; the apple among our pictures is our own drawing.
- The assistant's icon travels the same way: `agent_sign` in the settings (`src/agent_sign.rs`), `agent` in the `look` event. `crates/face/src/sign.rs` has the drawings and their movement. A new drawing needs a name in `Mark` in `src/agent_sign.rs` and in `AgentMark` there, at the same place in the list.
  Instead of a drawing it can be a picture, `own` or `app` in `Mark`. The person's own one is `assistant.png` in the settings folder and the icon of another program is `assistant-app.png`, so one does not remove the other. They are checked and saved by the same code as the picture on the Start button. `agent_picture` in the settings has the number of the last change and the program the icon came from, and travels in the `look` event too; the file is asked for only when the number changes.
  `agent_apps` offers assistants from the Start menu that are in the closed list `KNOWN`, with the icons Windows gives for them. A shortcut whose program is gone is left out. A full picture fills the circle, a sign without a background fits in it whole, and a white or black one gets a circle behind it, so that it can be seen on any glass.

When the bar or the dock changes its place or what it is made of (`rebuilds` in `src/look.rs`), the change has a number, and the `look` event carries it as `shift`:

1. The bar and the dock slide off the screen, still in their old shape (`crates/face/src/panel/steps.rs`, `crates/face/src/dock/shift.rs`). The bar's window waits that long (`Taskbar::hold` and `Taskbar::depart`).
2. The view takes on the new shape out of sight, the window moves, and `src/taskbar.rs` sends `landed` with the number.
3. The bar comes back from its new edge. It also comes back without `landed`, after 0.9 seconds, so it can never stay hidden.

Other changes, such as a slider or a colour, happen in place.

With the bar at the top (`Taskbar::raised`):

- `src/edge.rs` asks Windows to reserve the space (the same request as `SHAppBarMessage`, but sent straight to the Windows taskbar), so that maximised windows end below the bar and above the dock. Windows gives the space back
  on its own when the program ends, also after a crash. Checked on 25 December 2026.
- The hidden Windows taskbar keeps its 48 pixels at the bottom. The dock stands there, on every monitor that has a Windows taskbar, and asks only for what is missing.
  With the shelf turned off or the dock at the side these 48 pixels stay empty, because Windows gives no way to take them back without changing its settings.
- The dock can also stand at the left or right edge (`dock.side` in the style). It asks Windows for its whole thickness there, between the bar and the bottom of the screen, on every monitor. Only a real dock moves: `side` in `src/look.rs` answers “bottom” for the ordinary shelf, and `crates/face/src/look.rs` counts the same way.
  `src/dock.rs` works out every place from the edge inwards (`Rim`), so the window previews, the picker of applications and Launchpad open beside the dock. The view has one layout for all edges: it counts along the edge and into the screen (`crates/face/src/dock/rim.rs`).
- `src/autohide.rs` can give these 48 pixels back when nothing of ours stands at the bottom, by letting the Windows taskbar hide itself. **It is switched off (`ON`)** until someone sees on a real screen that the hidden taskbar does not flash when the pointer touches the bottom edge: Microsoft's documentation says nothing about it.
  It is a setting of the person, so the program notes in `taskbar-autohide.txt`, before the change, that it was us, and gives it back when the layout changes, when it ends, from the guard after a crash, and at the next start. Turned on by the person, it is never touched; turned off by them, it is not turned on again until the program starts anew.
  A monitor below another one rules it out, because the taskbar would slide onto it.
- The dock shows shortcuts and running programs together. `src/pins.rs` finds out which program a shortcut leads to. It ignores arguments that choose nothing in the program and accepts a program that runs from a folder with its version in the name, as Discord does.
- A separator is a shelf item like any other, `dockyard:gap:N`. It is never launched, no icon is looked up for it, and the assistant's reordering leaves it in place (`around_gaps` in `src/pins.rs`). Without a chosen place it goes between the last two icons,
  because at the very end it would stand next to the fixed line before the programs or the bin.
- The Recycle Bin (`src/trash.rs`, `crates/face/src/dock/trash.rs`) is not an item but a part with its own switch. Files dropped on it go the same way as deleting in Files, so what would be erased for good is refused. Emptying always asks through Windows.
  A hidden window hears about changes from the shell (`SHChangeNotifyRegister`) only while the bin is visible, so nothing is asked on a timer.
- Pop-ups hang below the bar (`bar_line` in `src/main.rs`) and open next to their button, wherever the style puts it.

**The island** (`bar.island`, `src/pill.rs`, `crates/face/src/panel/pill.rs`) is the same bar with the same view, gathered into a pill.

- It takes no room from other windows. When a window goes over it, only the clock stays, and the pointer brings the rest back. Which window that is, is judged by the pill at rest, so shrinking to the clock does not change the answer.
- The sides slide out around the middle part, which stays where it was, so nothing runs away from the pointer. The unfolded pill therefore stands off the middle of the screen (`aside`). Only when a side does not fit in the window does everything move.
- The window of the bar is 1400 × 490 all the time and is cut to what is visible (`win::clip`), so nothing flickers when the shape changes, and the mouse works right next to the pill. The view tells the shape, because only it knows how wide everything is: once before a movement, with room for both places, and once after it.
- A pop-up opens exactly on the pill and grows out of it (`crates/face/src/popup.rs`): `Seed` says where the pill, the cover and the clock are, and the pop-up starts as a cut-out of that size. The pill hides under it. On Start it goes to the bottom of the panel and lies there above it, and lets clicks through while it is on its way. The picker of applications and Launchpad open as in other styles.
- Notes from OpenBot's agents stand right under the pill, or at the right side while something has grown out of it.
- Work on files (`files::progress` in `crates/files`) shows as a ring in the pill and a line under the icon of Files. It is read four times a second while something is being done, and only this style hears about it.

**Living backgrounds** (`life`, `crates/face/src/life.rs`) are drawn under the content. On the bar they keep a slow pace, in an open pop-up they are quicker, and what nobody sees stands still. Under a pop-up, and when only the clock is left, nothing in the pill moves. The wave moves only while music plays. It does not listen to the sound, because that would mean recording it; it makes up the rhythm itself.

## Files, Launchpad and the Windows key

- `src/own.rs` holds what our three ordinary windows, Files, GitHub and Dockyard Center (`src/center_window.rs`), have in common: the icon on the bar and the remembered place. The title bar and its buttons are drawn by the view.
- `src/files.rs` joins the view (`crates/face/src/files.rs`) with `crates/files`. The crate knows the disk and nothing about windows. A folder opened from the shelf, Start or search goes through `files::take`;
  with the switch off it opens in Windows Explorer.
- Everything that changes the disk goes through `IFileOperation`, so questions, progress and the administrator prompt are those of Windows. Deleting is refused when a file would not fit in the Recycle Bin or the drive has none, because Windows would erase it for good.
  In the Recycle Bin itself the window deletes the chosen things for good (`Acts::erase`) after its own question, and empties the whole bin after the one of Windows. The assistant has neither.
- Files dropped on the window reach the view through `View::drop` (`crates/canvas/src/drop.rs`). Windows asks on the windows thread what would happen and waits for the answer, so the view has to know it at once.
- The side panel (`crates/face/src/files/side.rs`) shows every drive at once and its space when the drive answers. `places::drives` in `crates/files` asks each drive on a thread of its own and waits at most 150 ms for all of them together. A later answer comes as `files-drive`, and a drive that is silent is never asked a second time while the first question waits.
  Nothing is asked on a timer: the panel reads again when the window opens or comes to the front, after a change made in it, and when Windows says that a drive was plugged in or taken away (`hear_drives` in `src/files.rs`). The free space that comes with every opened folder is used too.
  The number next to the Recycle Bin is the one `src/trash.rs` already has. When the bin is not on the shelf, nobody counts, and there is no number until the bin is opened.
- `room_of` in `crates/face/src/files/words.rs` is the only place that says how much is left on a drive and whether it is little: less than a tenth and less than 100 GB. Little space is shown with weight and contrast, never with red, yellow or orange.
- Dragging files out is a loop of Windows on the windows thread until the mouse button is released. It starts after the frame (`Host::defer`), and a timer on the hidden window of the engine keeps the other windows moving and answering until it ends.
- Launchpad is one of the pop-ups (`Popup::Launchpad`), only as large as the screen. `src/dock.rs` keeps the dock above it. Its window is made ready shortly after the start only when the style has it (`popups::prepare`).
- `crates/face/src/launchpad/grid.rs` works out the grid (`arrange`) for Launchpad and for its picture in Dockyard Center. A size that does not fit the screen gets smaller, down to 40 pixels, and then the number of rows or columns drops. The settings keep what the person asked for (`launchpad_grid`), always within limits.
- Windows gives nobody the Windows key through ordinary shortcuts, so `src/keys.rs` listens to the keyboard with a low-level hook. The hook exists only while one of its switches is on, looks at the Windows key
  and at what is pressed together with it, and stores nothing. Shortcuts such as Win+D pass through untouched, and so does the key itself in a full-screen game or over a window running as administrator.
- Windows leaves out a hook that does not answer in time, for example on a busy computer, and then opens its own Start. So the thread of the hook has the highest priority, and `on_front` watches which window comes to the front: when it is the Start menu of Windows, ours opens in its place. It does not when a program sent the Windows key itself, after Ctrl+Esc, over a game, or while a taskbar of Windows is on the screen, because then its Start may have been clicked. Only the rule is covered by a test; it was never tried with real keys.
- The icons of Files and Launchpad are put on the shelf once (`own_tiles` in the settings). Removed, they do not come back, but the list of applications has them.

## What the assistant can do with the computer

The models get tools with a closed list of typed orders, so for ordinary things they do not have to click through Settings, which are closed to them anyway.

| Tool | Where | What for |
|---|---|---|
| `look`, `act`, `open`, `windows`, `screenshot`, `read` | `crates/desktop` | windows of other programs; `windows` can also close or minimise all but the named ones, and `screenshot` can save a full-size picture in Pictures\Screenshots |
| `dockyard` | `src/control.rs` | the bar, the shelf, music, weather, styles |
| `computer` | `src/computer.rs` | sound, brightness, theme, Wi-Fi, Bluetooth, power, what uses the most memory or processor, ending a program |
| `files` | `src/file_orders.rs` | finding, copying, moving, renaming, new folders, the Recycle Bin, undo, how a long change is going |

There is no shell, no free access to the registry and no restarting of Explorer. The two theme values are the only thing written to the registry.

How serious an order is, is decided in one place in each tool (`weight`), and `src/consent.rs` decides who is asked:

| Order | Dockyard's own assistant | Another application over MCP |
|---|---|---|
| reading: state, programs, finding files in the person's folders, how a change it started is going | at once | at once |
| volume, mute, output, brightness, theme, Wi-Fi or Bluetooth on, lock, sleep | at once | asks |
| copying, moving, renaming, a new folder, undo, in the person's folders | at once | asks |
| `close_all`, `minimize_all`, saving a screenshot | at once | asks |
| to the Recycle Bin, in the person's folders | asks, like about other steps that are easy to undo | asks |
| Wi-Fi or Bluetooth off, restart, shut down, sign out, ending a program | always asks | always asks |
| any file or folder outside the person's folders, also only looking for it | always asks | always asks |

“Always asks” is `Host::insist`: the question comes even when the person has turned questions off, and like every other one it is answered only by a click. A host that does not know how to ask so refuses. `Host::ours` says whose order it is, and also defaults to the careful answer.
It is a promise of `computer` and `files` only. `act` and `open` go by the person's choice, so with questions turned off the assistant does not ask when it does the same by clicking or typing in other programs, for example in a terminal. No text for people may say more than that.
The question about ending a program says how many processes will end. The one about files counts things, not names: places outside the person's folders come first and always with their folder, and when there is no room for all of them, it says how many more are outside.

Where a path given by a model leads is judged by `crates/files/src/judge.rs`. The person's folders are Desktop, Documents, Downloads, Pictures, Music and Videos. It follows links one folder at a time, so that it knows about a link to the network before Windows goes there, and judges both the place itself and what it leads to.
Never touched, and not even asked about: the network, Startup folders and the folders of PowerShell profiles, folders of Windows, of programs and of their settings, the Recycle Bin, and anything hidden. What is judged is not only the source and the folder but also the final path (`judge_result`), because a profile folder usually does not exist yet. When it is a link, both the link and what it leads to are closed: nothing may get its name, and no folder may be put where such a place would be inside it. A file keeps its ending when it is renamed.
The changes are made by the same `Acts` as in the Files window, so “Undo” there covers them too. Nothing is ever overwritten: a taken name is an error.
After the person's answer everything is judged again, and if anything changed in the meantime, nothing is done.

One change of files runs at a time, on its own thread. The turn for clicking is given back as soon as the person has answered, and after about five seconds the tool answers that the work goes on, so that volume or music do not wait for a long copy.
The result is told once, at the next use of `files` or with `status`, and only to the side that ordered it: Dockyard's own assistant, or the other applications, which count as one side here. A change done in part says what was done, what was not and that it must not be repeated, because a second undo would take back something older. The program still does not close or update itself before the end (`files::finished`).

Ending a program refuses Dockyard, parts of Windows and parts of other programs without asking. Closing windows only asks them to close: questions about unsaved work are left for the person.

In test builds the real computer and disk behind these tools do nothing. The tests use made-up ones (`Machine`, `Disk`).

## Limits of Claude, Codex and Gemini

The widget shows how much of the five-hour window and of the week is used, for every account separately. The numbers come from the programs installed on the computer, for the accounts they are signed in to.
Dockyard sees no token, opens no file of theirs and does not talk to anyone's servers itself. Nothing goes to a model, and no limit is used up.

| Account | Who is asked | Where it is described |
|---|---|---|
| Claude Code's own, and each one added in Dockyard | `claude`, the `get_usage` control request (`crates/chat/src/usage.rs`) | **nowhere, so it may change with any version**; checked with 2.1.346 in December 2026 |
| Codex's own, and each one added in Dockyard | `codex app-server`, `account/rateLimits/read` (`crates/codex/src/limits.rs`) | the documentation of the Codex app server |
| Google | Antigravity CLI, `agy usage --json` (`crates/chat/src/gemini.rs`) | the command is documented, the shape of the answer is not. **Written from public examples and never tried with a real account** |

- A program is started for one question and ends right after the answer, or after 20 seconds without one. A job object holds it, so it also ends when Dockyard is closed or crashes. The exception is `agy`, which updates itself in the background: only the process we started is ended, not what it started.
- Every part of an answer is optional, a kind of limit we do not know is skipped, and an answer we do not understand becomes a sentence in the pop-up. A value that is missing is unknown, never 0. The same goes for a number from before a renewal: a program may answer from its own memory, also without a network, and nothing in the answer says so.
  So nothing is asked while Windows reports no connection at all, and the last numbers stay dimmed.
- More accounts of Claude and Codex are added in Dockyard Center, next to the limits (`crates/face/src/center/widgets/accounts.rs`, `src/accounts.rs`); the Assistant section has the same Claude ones. Each account is an empty folder that Dockyard makes in `%LOCALAPPDATA%\app.polka.launcher`, `konta\2` or `konta-codex\1`, and gives to the official program in the variable its makers describe: `CLAUDE_CONFIG_DIR` for Claude Code, [`CODEX_HOME`](https://learn.chatgpt.com/docs/config-file/environment-variables) for Codex.
  What the program keeps in it is its own business: Dockyard never opens, reads or copies anything there. The usual `~/.claude` and `~/.codex` are left alone. Such a folder is never renamed either, because Codex may keep its sign-in in the Windows credential store under a name made from that path.
- Codex is signed in through [`codex app-server`](https://learn.chatgpt.com/docs/app-server), not `codex login`: it gives the address of the page, says how it ended and needs no console (`crates/codex/src/login.rs`). When Codex cannot wait for the browser on this computer, for example because the port is taken, it goes on with a code to type in. Signing in counts only after the program itself says whose account it is.
- A mark next to the folder, `1.trwa`, says that the account is being made or removed (`src/accounts/homes.rs`). An account with a mark is on no list, and the next start of Dockyard signs it out and deletes it. So nothing half-made stays after giving up, a failure, closing Dockyard or a power cut.
  Removing puts the mark first, waits until no program works on that account, signs it out with the official program and only then deletes the folder. If signing out fails, the account stays. A number is free again only once its folder is gone, and the choice for it in the settings goes too.
- The sign-in belongs to the program, not to the view, so Dockyard Center can be closed in the middle. News about it is numbered (`turn`), and a view skips older ones. Claude and Codex can sign in side by side, one program only once at a time.
- The Antigravity CLI keeps one account at a time, in the Windows credential store, and its documentation has no folder, profile or variable for another one ([installation](https://antigravity.google/docs/cli/install), [commands](https://antigravity.google/docs/cli/reference)). So there is no way to add a second Gemini account, and the page says so. Swapping its files or its home folder would be going around it.
- `src/limits.rs` keeps the list of accounts and decides when to ask: every 5 minutes while the bar is seen, every 30 when it is not, 10 seconds after a limit renews, and when the pop-up opens with numbers older than a minute. After a failure it waits 1, 2, 4… up to 60 minutes.
  One thread asks, one account after another, so there are never two processes. Accounts that are not on the bar are asked only for the pop-up or the Widgets section. With the widget off nothing is started. One question takes one to two seconds.
- Without a choice the bar has Claude Code's account, Codex and Gemini, if they have numbers. An account added next to the limits is on the bar at once (`welcome` in `src/limits.rs`). The rest is switched on in Dockyard Center, in Widgets, together with the look (`limits` in the settings).
- The look is one of three (`detail`): only the rings, rings with numbers, or everything with labels. `windows` says whether the rings show both windows or one, `size` how large they are. The sample in Dockyard Center is drawn by the same code as the bar (`crates/face/src/limits.rs`).
  A change that needs a different width takes away the width kept in the style (`free_limits` in `src/look.rs`), because in a field made narrow earlier most choices would change nothing.
- Every account is a button of its own, with its own hint and a pop-up only about it (`apart` in the settings, on by default). Switched off, all accounts share one button and one pop-up. For the layout of the bar both are one piece, `limits`, so a style moves them together.
  The bar says whose pop-up to open (`about` in `open_popup`), and `aim` in `src/limits.rs` remembers it until the pop-up closes. A click on another account moves the open pop-up there instead of closing it.
- `crates/face/src/limits.rs` draws both windows as two joined rings, the five hours outside and the week inside, with the logo in the middle, and has the texts shared by the bar, the pop-up and Dockyard Center. Claude Code gives the levels for the colours (`warning`, `critical`); for the others they are 75 and 90.

## Programs Dockyard can install

Some widgets need a program that may not be there. Each of them then has a button (`crates/face/src/install.rs`), and `src/install.rs` does the rest. Nothing is ever installed or updated without a click.

| Program | Installed by | Updated by |
|---|---|---|
| Claude Code, Codex, Antigravity CLI | `winget install`, exact package, only from the `winget` source | `winget upgrade` when winget put it there, otherwise its own `update` command |
| OpenBot | `winget install` | itself |
| Aeri | the installer from the [releases of its makers](https://github.com/grapedjuice/aeri/releases), checked against the size and SHA-256 that GitHub gives | itself |

- The list is closed. A view sends only the name from the table, never a package or an address. An order with nothing to do is ignored: the program has to be missing or known to be older than the newest one, or the view has to say (`stale`) that the limits cannot be read with it.
- Codex that belongs to the ChatGPT app (`%LOCALAPPDATA%\OpenAI\Codex\bin`) has no update button, because the app replaces it.
- Whether something is newer is asked at most once a day for each program, and only when the limits pop-up or the Widgets section opens. A question that failed can be asked again after ten minutes. Winget says what is newest, and the program says its own version. If a program stays older after an update, for example because it follows a slower channel, that version is not offered again, also after a restart (`enough_versions` in `config.json`).
- Installing means accepting the terms of the maker, so the note next to the button says it before the click. Windows may ask for permission on its own; Dockyard does not answer it.
- While it goes on, there is a thin bar and a sentence next to the button (`crates/face/src/install.rs`): the stage (`waiting`, `downloading`, `checking`, `installing`, `finishing`) and, when it is really known, how much is downloaded. Without that the bar only moves. `advance` in `src/install.rs` tells the views about a new stage at once and about numbers at most five times a second, and only when something visible has changed. For two minutes after a success the version stands in place of the button; after a failure there is the reason and another try.
- Aeri is downloaded by Dockyard, so its numbers are exact. Winget (1.30 and newer) shows its progress only in a console, so `src/install/terminal.rs` gives it a hidden one, a part of Windows (ConPTY) that ends together with it. `Reader` in `crates/agent-api/src/winget.rs` reads sizes, percents, the address and the order of lines, never words, so the language does not matter. The own `update` commands of the programs say nothing that can be read. If Dockyard ends while winget is working, the console closes and winget stops too, so Dockyard refuses to close or update itself until the installation is done (`install::idle`). `tools\swap.ps1` does not ask.
- One installer runs at a time, and the next one waits for its turn. After 20 minutes the view says that it takes long, but the installer is never killed halfway and is waited for to its end, so a second one does not start next to it. Downloading Aeri has 15 minutes.
- The saved installer of Aeri is checked again and stays open for reading only until it ends, so nothing can put another file in its place in between.
- Some codes of winget are not failures: nothing newer, already installed, and a restart needed to finish. They are described in its own `returnCodes.md`.
- A program that is already running has the `PATH` from before the installation, so `crates/agent-api/src/winget.rs` looks for new programs where winget puts them.
- A debug build installs nothing. Nothing was ever really installed by a test: they check only the orders, the choice of the file and its sum.

## OpenBot

[OpenBot](https://github.com/openbot-hub/openbot) is a separate program with a team of AI agents. The widget shows the agents that allow Local scripts, who of them needs a person or is working, and when their next routine starts. Other agents are not on OpenBot's list, and the pop-up says so. Agents of this computer are only shown. Agents of a server can also be written to, see below.
Its licence is PolyForm Noncommercial, so nothing of it is here, neither code nor texts nor the logo. Only its commands and the names of its fields are used, and the picture is ours.

- `crates/openbot` finds the program in its usual folder, or where its installer wrote it down, and reads the version from the file. Agents come only from the official command, `resources\cli\openbot-cli.mjs`, run with the `node.exe` found in `PATH`. Of its commands only `list` and `routine list` are ever used, and a test watches over it.
- The command works only when the person has turned on **Local scripts** for an agent in OpenBot. OpenBot then keeps a password in `%APPDATA%\OpenBot\automation`. Dockyard checks only whether that folder exists and never opens it.
  The setting lets every program of the same Windows account give orders to that agent. So the pop-up says where it is, says this too, and leaves the choice to the person. Without it the widget still shows whether OpenBot is running.
- `src/openbot.rs` looks at the list of processes every 15 seconds and asks about agents and the times of their routines every 5 minutes, at once when OpenBot starts, and when the pop-up opens with a list older than a minute. After a failure the first three tries come every 30 seconds. All of it only while the widget is on a visible bar or the pop-up is open. Otherwise nothing is started or checked.
- What each agent is doing (`status` in the answer of `list`) comes from OpenBot 0.96.6 and newer. With it `list` alone is asked every 15 seconds, about 0.1 s of Node.js each time, and the times known already are kept (`known` in `agents`). An older OpenBot is asked only every 5 minutes, and the pop-up says what is missing. Without an answer, or after a break in asking (a hidden bar), nobody is shown as working.
- The faces are drawn by us from the number of the agent (`crates/face/src/openbot/faces.rs`), because OpenBot does not give their look. A person can paste or choose a picture for each agent in Dockyard Center (`crates/face/src/center/widgets/faces.rs`). `crates/face/src/cutout.rs` takes a plain background away and makes it 96 × 96, and `src/openbot/faces.rs` keeps it in `openbot-faces.json` next to the settings.
  On the bar the agents stand by name and do not change places when somebody starts or finishes work, so a click meets the one it was meant for. As many as fit in the chosen width are shown, then “+4”. When not all fit, those who are seen stay, and give their place only to somebody more urgent, except the one whose conversation is open. A click on a face of an agent from a server, or on the bar right by it, opens the conversation above that face.
- The agents are alive (`crates/face/src/openbot/life.rs`) on the bar, in the pop-up, in the conversation, on the notes and in Dockyard Center. The free ones blink, look around and sometimes sway. The working ones look from side to side and nod, the one who needs a person looks straight ahead and hops, and the one who has just finished is glad for a few seconds. The eyes also follow the pointer.
  Every movement is short and drawn 30 times a second. Between movements nothing is drawn. A hidden bar, a closed pop-up, a page scrolled away or animations turned off in Windows stop it completely.
- A person can also point to a folder with pictures for everyone (`openbot_folder`, `src/openbot/folder.rs`). A PNG named after an agent goes to that agent and to nobody else; only letters and digits are compared, because an agent may be called “CI/CD”. Each of the others draws one from the rest by its number, always the same, and nobody gets one that is taken while free ones are left. A new agent gets one by itself, and a new file or agent changes the look of very few. A picture chosen for a single agent is always first.
  A picture may come in layers, all of the same size: `Ada.png` is the whole one, `Ada.body.png` has no eyes and `Ada.eyes.png` has nothing but them. Then the eyes move apart from the body. Other eyes for a mood are optional: `Ada.eyes-working.png`, `Ada.eyes-waiting.png` (needs a person) and `Ada.eyes-happy.png` (has just finished). A layer is never given to an agent as a picture of its own. Without both layers, or when their sizes differ, the whole picture is used and moves as one. A picture chosen for a single agent comes alive in the same way: the program opens the dialog, because only it can see the layers next to the file, and keeps them in `openbot-faces.json`.
  Files are read where they are, at most three folders deep, and those whose names start with “_” are left out. Views get them made smaller, at most 96 × 96, once for all windows. Nobody watches the folder: it is read again when the pop-up or the page in Dockyard Center opens, and when something has changed there, the other views are told.
- Times come from `routine list`, asked for at most 20 agents that have an active routine. When some times could not be had, the pop-up says it by that agent, and nothing is called the next one. All questions together have 10 seconds, one runs after another, and a job object ends each with everything it started, also when Dockyard is closed or crashes.
- Every field may be missing. A time that has passed is not shown, because nobody knows whether the routine has started. When OpenBot closes, its agents disappear from the widget.
- The picture in the corner of the pop-up is the icon of the installed `OpenBot.exe`, read by Windows on demand (`openbot_icon`). It is never in the project. Without OpenBot on this computer our own drawing stays.
- The button starts `OpenBot.exe` like any other program. Only one OpenBot can run, so a second start brings its window to the front.
- `crates/face/src/openbot/words.rs` has the sign and the texts shared by the bar, the pop-up and Dockyard Center.

**OpenBot on another computer.** In OpenBot 0.96.6 and newer a person can make a connection for an app “on another computer or in the cloud” (Server Settings, MCP access) and gets an address and a key. Pasted in Dockyard Center (`crates/face/src/center/widgets/server.rs`), they bring the agents of that server to the bar. Local scripts, Node.js and OpenBot on this computer are not needed then, and agents of this computer are not shown.

- `crates/openbot/src/server.rs` calls the MCP tools of OpenBot, each as a single `POST`: `list_agents`, `start_task` and `send_task_message` for what a person has written, and `wait_for_task` and `get_task_result` for the answer. Nothing else can be asked from there apart from the chats below. It takes only `https`, follows no redirects, so the key goes nowhere but to the pasted address, keeps no cookies or cache, and stops after 20 seconds (45 when the server waits with us for an answer) or 2 MB.
  With the Chats permission it also calls `search_chat` and `send_chat_message`; `tools/list` tells whether the key has it, and leaves nothing on the Recent activity list.
- The key may also allow giving agents tasks, and OpenBot does not offer a weaker one. So Dockyard Center says it, and also that the questions and answers pass through OpenBot's servers.
- `src/openbot/chats.rs` shows the main chat of each agent, the same one as in OpenBot, when the person has selected Chats for the connection. It is only in memory: never in a file, a log or a tool of the assistant, and disconnecting forgets it.
  OpenBot gives no whole chat, only messages with a searched text. So five common letters are asked for at once, 20 messages each, and joined into one list, which begins where all five reach. A message with none of them, such as “?”, is not seen. Tasks and channels are not a part of it.
  A chat is fetched when somebody opens it, after its agent has started or finished work, and, while the chat is open, every 25 seconds when the agent works and every minute when it does not. For the list in the pop-up at most 20 agents are asked, each once and then after a change.
  With this permission a message written here goes to that chat instead of a separate task. It is kept in `openbot-talks.json` only until it is seen there. The answer is looked for when the agent is free again: with every list for the first 2 minutes, then every 2 minutes, after 10 minutes every 10, after an hour every hour, and after a week no more. The note by the bar then has the agent's own words. Only a message newer than those known at the time of sending counts as an answer.
  OpenBot does not say in a chat that an agent waits for a person's consent, so with this permission there is no note about it for messages written here.
- `src/openbot/talks.rs` keeps the conversations in `openbot-talks.json` next to the settings: up to 40 messages for an agent, long answers cut. Without the Chats permission OpenBot shows a connection only the tasks it has started itself, so conversations held in OpenBot are not here, and the pop-up says how to change it. Disconnecting, or connecting again, deletes the file.
  Every message has a number of its own, and one sent again goes exactly where it went the first time, so OpenBot can tell it is the same one. Messages to one agent go one after another. For the first 10 minutes the server itself waits with us for the answer, 25 seconds at a time. Then it is asked every minute, after an hour every 5 minutes, after a day every hour, and after a week only once after each start. A break in the network never marks a task as failed. Waiting goes on with the pop-up closed and after a restart.
  Only what a person does in our own windows leads there, never the assistant's tools. A question for consent cannot be answered this way: the pop-up says that it waits in OpenBot. Answers are drawn as text (`crates/face/src/format.rs`), never as HTML.
- `src/openbot/notice.rs` shows the notes by the bar, at most three, one for an agent. Their window is made with the first note, never takes the keyboard and closes when unused. They come with an answer to a message sent from here, and when the list shows that an agent has finished or needs a person. Nothing is shown while the pop-up is open or when Windows says that a game, a presentation or a full screen is on. The switch is `openbot_notices`.
- `crates/openbot/src/secret.rs` keeps both in Windows Credential Manager as “Dockyard: OpenBot”. They are saved only after the server has answered. A view gets the name of the server and nothing more, and `Link` does not print the key. “Disconnect” removes them here; the key itself is revoked in OpenBot.
- The server is asked every minute, and every 15 seconds while the pop-up is open or for 2 minutes after a message to a chat, only when the widget is on a visible bar or the pop-up is open. Not more often, because OpenBot writes every question on its Recent activity list and keeps only the newest 200 entries, so Dockyard slowly pushes the others out. Dockyard Center says so. After more than three failures it is asked every 5 minutes, or every 30 seconds with the pop-up open. A break in the network keeps the list, but nobody is shown as working. A refused key takes the list away.
- The server says only whether an agent is busy, so nobody is shown as waiting for a person, and there are no routines. The pop-up says so.

## Notifications

The bell next to the clock opens our own list of what Windows keeps in its notification centre, by program. The button in the calendar opens it too, also when the bell is off. Banners are still shown by Windows, and nobody's notification settings are changed.

- `src/notices/source.rs` asks Windows through `UserNotificationListener`: whether reading is allowed, the list, and the removal of chosen ones. Asking for the permission may show a question of Windows, so it happens only after a click on “Allow”, and from the thread of the windows, as Windows requires. When Windows refuses, the pop-up says so and opens the right page of its settings, or the list of Windows itself.
- The event `NotificationChanged` is only for packaged programs; ours gets the error 0x80070490. The folder with the database of notifications gave no sign when one arrived (tried on 27 December 2026). Windows writes in the registry when each program last sent something, under `Notifications\Settings`, so `Signal` sleeps until anything changes there. It reads nothing from that place. Then the list is asked for once, 0.6 s later, so that a series is one question, and not more often than every 3 seconds. One question takes about half a second. Whether every removal made elsewhere gives a sign is not known, so the list is also asked for whenever the pop-up opens.
- All of it works only while the bell is on a visible bar or the pop-up is open. Otherwise the signal is closed and the list is forgotten.
- What notifications say is private. It is kept in memory only, never in `config.json` or the log, and goes to the view of the pop-up alone. The bar gets two numbers (`notices-sign`), and Dockyard Center asks for them. The settings keep only `number` and `seen`, the time of the last look. No tool of the assistant gives the list, and its `dockyard` tool does not open the pop-up. A screenshot taken while the pop-up is open does show it, like anything else on the screen.
- The pop-up gets at most 200 notifications, titles up to 140 characters and texts up to 800, without control characters and those that turn the direction of writing. It draws them as plain text only.
- “Clear all” removes, by their numbers, the notifications that the pop-up showed and the older ones it only counted. `ClearNotifications` is not used, because it would also take one that came a moment ago and that nobody has seen. The time of the last look moves only once the pop-up says that it is open, so what comes before that is still marked as new. Two seconds later the list is asked for again, and what Windows has kept comes back.
- A click opens the program, or brings its window to the front. Windows gives other programs no way to “click” a notification, so it does not lead to a particular conversation.
- `crates/face/src/bell.rs` is the bell on the bar, `crates/face/src/notices.rs` the pop-up, and `crates/face/src/notices/said.rs` says when a notification came.

## Calendars

There are two ways to connect one, and both only read. The calendars stand on the same list, up to eight in all.

A person pastes the address of a calendar in the Connections section of Dockyard Center (`crates/face/src/center/connections/calendars.rs`). For Google Calendar it is the “Secret address in iCal format” ([Google's help](https://support.google.com/calendar/answer/37648)),
and any other calendar published in this format works too. Such an address allows only reading. The other way is signing in with Google, described below.

- Anyone who knows the address can see the whole calendar, so it is kept like a password: in Windows Credential Manager, as “Dockyard: Calendar 1” and so on (`crates/calendar/src/secret.rs`). It is saved only after a calendar was really found there. `config.json` has the number, name, colour and switch of each calendar. A view, an event and a log get the name of the server and nothing more, and `Link` does not print the address. The assistant and other programs have no way to it, nor to the events. When `config.json` is lost, the addresses that are still in Windows come back to the list, so that they can be seen and removed.
- `crates/calendar/src/link.rs` asks through `Windows.Web.Http`: only HTTPS (`webcal://` becomes `https://`), no names or passwords in the address, at most three redirects, each checked the same way, 32 MB and 60 seconds. `Link::kind` recognises two addresses that are easily copied from Google by mistake: the one of the page itself, for which nobody is asked, and the public one, which answers 404 when the calendar is not public. Dockyard Center then says which address is needed.
- `src/calendars.rs` has one thread that only waits, and every question goes on a thread of its own, so a silent server does not hold the other calendars. Every switched on calendar is asked every 30 minutes, and at once when the pop-up or the Connections section opens and the answer is older than 5 minutes. After a failure it waits 1, 2, 4… up to 30 minutes from the end of the last try, the last events stay, and the views say what is wrong. Without a calendar it sleeps and nothing is asked. How soon a change gets into the file is up to the calendar's own server.
- The events are only in memory. `Calendar::between` works out the ones between two moments, also from repeated events, and the pop-up asks for the month it shows and for the next two weeks. Times without a zone and whole days belong to the clock of the person who looks, so these come with a day to spare and `crates/face/src/calendar/agenda.rs` picks the right ones.
- The file is written by somebody else. The parser never stops the program, skips what it does not understand, and the work on repeated events has a limit, as has the number of changes to single dates. Titles and places are drawn only as text, and “Join” opens only an address that starts with `https://meet.google.com/`.
- A repeated event keeps its local hour when the clocks change, by the rules of the zone given in the file (`VTIMEZONE`). A zone that the file does not describe is read as the time of this computer, also when the end of the repeating or an exception is given in UTC.
- Not supported, so only the first date of such an event is shown: weeks of the year and days of the year (`BYWEEKNO`, `BYYEARDAY`), repeating more often than daily, several hours in one rule, and calendars other than the Gregorian one. A change made to “this and following events” is read as a change of that one event.
- The pop-up has a fixed window and a card as high as its content (`popup::Frame::hugging`). Choosing a day does not change the height, because the card stands by the bar and the days would move away from under the pointer. The colours of calendars are in `crates/face/src/calendar/agenda.rs` (`Tone`), and the program knows only their names.
- The hint of the clock on the bar also says what is on today (`dates` in `src/bars.rs`).

### Signing in with Google

A click on “Sign in with Google” opens Google's page in the person's own browser, never in a window of ours. After the consent their main calendar and those they show in Google Calendar come to the list, as far as there is room.

- Dockyard introduces itself with an OAuth client. It is looked for in `google-client.json` in the settings folder each time Dockyard Center asks, and then in what was put in at build time (`DOCKYARD_GOOGLE_CLIENT`, `id|secret`). Only the id and the secret are read from the file, never the addresses in it. Without a client Dockyard Center does not mention signing in at all. How a maintainer makes one is in [google-sign-in.md](google-sign-in.md).
- It asks for two rights: to read the list of calendars and to read the events. Google lets a person untick either, so the answer is checked and Dockyard Center says which one is missing.
- `crates/calendar/src/google/door.rs` waits for the browser on `127.0.0.1`, on a free port chosen by Windows, for five minutes and only for this one sign-in. Any program or open page can knock there, so only a request with the right `state` counts; the others are turned away and the waiting goes on. The code from Google is useless without the `verifier` that never leaves the program (PKCE). The page shown in the browser has only our own words, no scripts and nothing from the request.
- The lasting pass is kept only in Windows Credential Manager, as “Dockyard: Google”, together with a hash that lets Dockyard notice a different account at the next sign-in. The pass for an hour is only in memory. Which calendar is which is there too, under the same names as the iCal addresses, because the id of a Google calendar is often an e-mail address. For the same reason a name that looks like an e-mail address is shown but not written to `config.json`. The format of `config.json` has not changed: a Dockyard from before signing in says of such a calendar that Windows no longer has its address.
- `crates/calendar/src/google.rs` asks the Calendar API for events from half a year back to a year and a half ahead, at most 10 000 of one calendar. Google works out the repeated ones, so the rules above do not apply to them. Everything later is the same as with a file, also how often it asks. As with a file, called off events are left out and declined ones are shown. Working locations are left out, because they would mark every day.
- When Google ends the sign-in (the time of a trial client, a changed password, a consent taken back), the calendars and their last events stay, nothing more is asked, and there is a button to sign in again. The same account then gets back exactly the list it had; it is known by the hash, or by the main calendar when Windows no longer has the pass. A different one replaces the calendars of the previous one.
- Signing out forgets everything here first and then asks Google to take the consent back. When Google does not confirm that, Dockyard Center says so. A sign-in that came to nothing is only forgotten: taking the consent back would also sign out Dockyard on another computer.
- A failure in the middle, for example when the settings cannot be saved, gives every entry in Credential Manager back what it held before.
- The assistant and other programs have no way to any of this. A failure is only said in our own words: what Google answered goes neither to a log nor to a view.

## The window of Dockyard Center

Dockyard Center is one ordinary window (label `center-window`, `src/center_window.rs`, view `crates/face/src/center.rs`). The menu of the bar, Start, search, the gears of pop-ups and starting the program again all open it, or bring it to the front when it is there.
It stays open next to the desktop, so whatever changes elsewhere has to reach it as an event. A closed window hears nothing and asks for everything when it opens. The view is told when nobody sees it (`watched`), and then a minimised window stops asking about the fans.
The menu on the left does not change with the style. Each section is a file in `crates/face/src/center`, and `crates/face/src/center.rs` says how one is joined in.

`center::open_at` in `src/center.rs` opens Dockyard Center on a chosen section. The number of the section is written twice, in `Chapter::ALL` in `crates/face/src/center.rs` and in `src/center.rs`. Keep them the same.
The pop-ups of music, limits, OpenBot and, once a calendar is connected, the calendar have a gear in the corner (`popup::gear`) and no settings of their own. It calls `widget_settings` with a name from a closed list. The name waits in the note of the window as `at`, and the section it belongs to scrolls to the settings of that widget and marks them for a moment. The buttons in Connections lead to Widgets the same way (`desk.go`). A new gear is one entry in `Widget` (`src/center.rs`) and one in `Chapter::home`.
Where YouTube Music opens, what Aeri is and whether music from other programs is shown are only in the Widgets section. When a player cannot be opened, the music pop-up says so and has a button that leads there.

The music pop-up can also shuffle, repeat and change the volume of the player:

- Shuffle and repeat go through Windows (`src/music/modes.rs`), and a button is there only when the player says it can do it. The answer is what the player really shows, not what was asked for.
- Aeri does not offer them to Windows. `src/music/remote.rs` connects to the local port that Aeri opens after a person turns on Settings › Connections › Stream Deck in it. It has no password, so other programs on the computer can use it too, and the pop-up and Dockyard Center say so. Dockyard checks that the port belongs to Aeri, sends only shuffle and repeat, and is connected only while the pop-up is open. Without the switch it asks again when the pop-up opens or gets the focus, never on a clock.
- The volume (`src/music/loudness.rs`) belongs to the program that makes the sound, never to the whole system. Without a sound there is no slider. An order carries the number of the player whose volume the view shows, and the program ignores it when another one plays by then.
- `crates/face/src/level.rs` has the behaviour shared by the bar, the control center and the pop-up: the wheel and the slider. One order is on its way at a time, the newest value goes next, and late news does not pull the slider back.

News for the assistant's section goes out as the event `assistant`, only when this window exists. The event `agent` belongs to the assistant's own windows: it carries the loudness of the microphone and every word, so Dockyard Center does not listen to it.
A sign-in and a download run in the program, not in the view, so they go on after the window closes, and the view asks about them when it is shown again. What failed in the meantime waits in the note of the window that asked (`trouble`, `failure`).

## Keeping it light

Dockyard draws its windows without a browser. The one exception is the player of YouTube Music, a WebView2 window that is made only when someone turns it on. The fan service runs only while fan control or motherboard readings are on. A new feature stays cheap if it follows these rules:

- All windows are drawn by `crates/canvas` on one thread. It sleeps until something happens, and nothing is asked on a timer just to draw. A view asks for a frame only while something moves (`cx.soon`, `cx.later`, `cx.round`); at rest `Stage::due` is empty, and tests check it.
- Painting is what costs. Whatever moves or changes often gets a small layer of its own (`.layer()`), so that only it is painted again. Moving, fading and clipping a layer costs no painting. Lists draw only the rows that are seen (`crates/face/src/reel.rs`).
- With the screen off or the computer locked nothing is drawn at all. A picture lost with the graphics driver is made again by itself (`revive` in `crates/canvas/src/host.rs`).
- A hidden window keeps no picture, so pop-ups, the tooltip, the window previews and the assistant's windows are made when first needed and then stay. Files, GitHub and Dockyard Center are gone once closed. Start or Launchpad is made ready shortly after the start (`popups::prepare`).
- Nothing on the windows thread may take long. A question to the disk, the network or another program goes to another thread, and the answer comes back with `faces::post`. Pictures are read and shrunk there too (`crates/face/src/album.rs`).
- The titles of windows can change many times a second. The bar and the dock change the text of a button then, but share out their room again only when programs come, go or take turns.
- Anything that moves all day keeps a slow pace: living backgrounds draw a few times a second (`crates/face/src/life.rs`), and no window draws more than 144 frames a second.
- Gauges and rings on the bar move to a new number with `Motion::glide`, in at most 18 steps and fewer when the change is small.
- The weather is asked for at most every four minutes. A new unit or another thing next to the degrees (`weather_option`, kept as `weather_look` in the settings) redraws the views from the forecast that is already here.
- A view that nobody sees hears it through `watched` and stops asking and moving.
- The trials in real windows (see Building) say how long a window takes to open, how much processor it takes at rest and how much memory, also with each style (`TRIAL_STYLE`). `tools\measure.ps1` measures the running program.

## Starting with Windows

`src/autostart.rs` keeps one task in the Task Scheduler for the person's own account, without an administrator. Windows runs the programs from the `Run` key one after another, some time after signing in, so Dockyard waited for all that stood before it. A task starts at the sign-in itself.

- It starts with the ordinary rights of the person, also on battery, and nothing ends it after some time. An old entry in `Run` is moved to the task at the next start, once the program is up: after a failed update the previous version comes back, and it knows only the entry. One that a person has turned off in Task Manager stays off, and one that starts another copy of the program is left to it. The list of startup apps in Windows no longer shows Dockyard; the switch is in Dockyard Center, under Program.
- When Windows does not take the task, the entry in `Run` is used as before. There is never both.
- So early there may be no Windows taskbar yet. `src/tray.rs` waits for it for up to a minute before it makes its own window for the icons of programs.

## One bar for each monitor

`src/taskbar.rs` asks every second whether the bars are alive, and the windows thread answers for each of them. The Windows taskbar is hidden only on a monitor where ours stands and answers, so a monitor whose bar is not up yet keeps its taskbar. After a few seconds of silence the Windows taskbar comes back, and after two minutes the program ends, so that it can be started again, but never while it copies files or installs something.

## Settings

They are in `%APPDATA%\app.polka.launcher\config.json`. The folder keeps the program's former name so that nobody lost their settings
or signed-in accounts after the change to Dockyard. The `polka:muzyka` identifier in saved shortcuts stays for the same reason.

What this version does not know in the file goes back into it at every save, so that nothing is lost after a return to a newer version. A broken entry looks the same, so each part is read back on trial (`with_foreign` in `src/config.rs`): when the unknown entry would change what is read, it is left out. Headers of the motherboard (`fans.sockets`) never go back this way.

A value of the wrong kind loses only itself (`salvage`): the rest is read, and the file as it was is put aside.
