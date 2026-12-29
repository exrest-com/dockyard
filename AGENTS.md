# Dockyard: before you start

Notes for coding agents, and for people who want to know what the code does not show. What the program is, how to build it and where things are is in
[docs/architecture.md](docs/architecture.md), how to send a change in [CONTRIBUTING.md](CONTRIBUTING.md).

If there is a `CLAUDE.local.md` next to this file, read it too. It holds private notes of the person you work for, and nothing from it may leave their computer.

## Already decided

- **Language:** everything on GitHub is in English: documentation, commit messages and release notes. There is a Polish README next to the English one, and release notes have a Polish part.
  The `tools` folder is in English too. The code comments are in Polish.
- **The interface is in English and Polish.** Both texts stand next to each other where they are used: `t("Zamknij", "Close")` from `ui/words.js`, `data-en` in HTML, `say!` and `pick` from `crates/words` in Rust.
  There are no files with translations. `node tools\words.mjs` lists texts that exist only in Polish, and GitHub runs it too. At first the language is the one of Windows: Polish on a Polish one, English on any other.
- **Commit messages** have no co-author lines for AI tools, and neither do pull requests and release notes.
- **Licence:** GPL-3.0. Third-party parts are listed in [THIRD-PARTY.md](THIRD-PARTY.md); add to it whatever you bring in.
- **Lightness.** The program should be as light as possible and need no other programs in the background. The rules are in docs/architecture.md, under “Keeping it light”.
- **Look:** dark, blurred glass, large rounded corners, icons that move on hover. No red, yellow
  or orange close and power buttons. No outline around the whole.
- **Weather and weekdays** move on their own, not on hover. The widget on the bar has no Open-Meteo label. Their licence requires a link next to the displayed weather, so the weather pop-up has a small grey one at the bottom, also when its other parts are put away.
  What stands next to the degrees, the unit and the parts of the pop-up are chosen in Dockyard Center. The forecast always comes in Celsius and km/h, `ui/sky.js` turns it into the chosen unit, and a change of the look asks Open-Meteo for nothing.
- **The desktop preview in Dockyard Center** stays.
- **Styles:** three templates, Dockyard (the default), macOS and Island (Wyspa), plus styles people make and share as files. Widgets are moved on the preview with a ghost and made wider or narrower there.
  Wygląd keeps styles, colours and glass, and layout in three separate parts. The preview is one and the same in every section: a click switches, a drag moves.
  The format is in [docs/styles.md](docs/styles.md). There is no Apple logo; anyone can put their own picture on the Start button.
- **Island (Wyspa):** a pill at the top that grows into what is clicked, with the dock at the bottom. At rest it shows only the middle part, and only the clock when a window goes over it. Living backgrounds (Fala, Zorza, Latarnia, Pogoda) and materials (Szkło, Grafit, Czerń) can be chosen in every style. The other two styles stay as they were, also pixel for pixel.
  The idea of such an island came from [LOFF](https://github.com/Lernoff/loff-tablet), which has neither its source nor a licence, so nothing of it is here: no pictures, texts or measurements. The wave never listens to the sound of the computer.
- **Coloured window buttons** (red, yellow, green, on the left) are only in our own windows in the macOS style. Everywhere else the rule about no red, yellow or orange stays.
  Other programs keep their buttons on the right: Windows has no setting for it, and many programs draw their own.
- **Apple's design kits** may be used only for mock-ups of software for Apple systems, and their licence forbids putting any of it into a program. Nothing from them is in the project: no files, icons,
  measurements or colour values. The macOS style follows only the general character, and everything is drawn by us. Keep it that way.
- **Dockyard Center menu:** Wygląd, Nakładki, Widgety, Połączenia, Wentylatory, Asystent and Program, flat, with a bar next to the current section. It looks the same in both styles. Dockyard Center is always an ordinary window: its small pop-up was taken away on purpose. In Nakładki, Widgety and Połączenia every item has its own page, chosen from a row of tiles; no long lists. The assistant's settings are there, not in the assistant's own window.
- **The dock** may stand at the bottom, left or right (`dock.side`), only in a style with a dock. The bar stays at the top or at the bottom, never at the side.
- **Files and Launchpad:** the file window has two looks that change with the style, Dockyard (tiles) and macOS (columns). It is called “Pliki”, so that it is not confused with the
  “Eksplorator plików” of Windows. Deleting always goes to the Recycle Bin. Only from inside the bin can things be deleted for good, after a question that starts on Cancel; emptying all of it is asked about by Windows. Windows Explorer stays; Win+E opens our window only after a switch is turned on. Launchpad exists only in the macOS style.
  The Windows key opens our menu in every style. Tabs, network drives and coloured labels were left for later.
- **The Recycle Bin** stands at the right end of the shelf and the dock, after its own line, and can be hidden.
- **The README** is short and visual: a header with containers standing on the bar, six tiles and Dockyard Center. Technical details go to docs/architecture.md.
- **Volume over the music widget** and in its pop-up changes only the player, not the whole system. The control center has no player, because there is one on the bar, and shows a percentage next to every slider.
- **Tooltips** are our own everywhere (`ui/tips.js`), never those of Windows. Write them in `title` as usual. The icons of the shelf and the dock have a label of their own (`#label` in `ui/bar.js`), so their `title` stays empty, otherwise two names show at once.
- **Shuffle and repeat** go through Windows. Aeri does not offer them there, so for it Dockyard uses the connection that a person turns on in Aeri (Settings › Connections › Stream Deck). It is never turned on for them, and the pop-up says that other programs can use it too.
- **Window previews** appear only when a program has at least two windows.
- **GitHub** shows everything in our own window. The GitHub website opens only from a button.
- **Limits:** a widget on the bar, off by default, for every Claude and Codex account and for Gemini. The numbers come from the installed programs (Claude Code, Codex, Antigravity CLI), for the accounts they are signed in to. Dockyard never touches a token, the files of those programs or anyone's servers. More Claude and Codex accounts are added next to the limits: the official program signs in by itself, in a folder that Dockyard makes for that account, never looks into, and deletes whole after the official sign-out. The usual `~/.claude` and `~/.codex` stay untouched. The Antigravity CLI keeps one account at a time and has no official way to have more, so the page says so and nothing goes around it. Both windows are two joined rings with the logo in the middle, without an hourglass. The rings have the colour of the style; the colour of the logo is a switch. Every account has a field of its own on the bar, with its own hint and pop-up; one field for all is a switch. There are three looks: only the rings, rings with numbers, everything with labels. A narrow widget keeps the rings of all accounts, not of one.
- **Limits show what is left**, in numbers, rings and texts, not what is used. The programs give what is used, and `remaining` in `ui/limits-words.js` is the only place that turns it around.
- **Installing other programs:** only from the closed list in `src/install.rs`, only after a click, from winget or, for Aeri, from its makers' releases with the sum checked. An agent never really installs anything while testing.
- **OpenBot:** a widget on the bar, off by default, that shows whether it is running, its agents with what each is doing now, and their next routines. On the bar there are only faces, as many as fit. OpenBot does not say how its agents look, so their faces are our own (`ui/openbot-faces.js`), and in Dockyard Center a person can point to a folder with pictures for everyone or paste one for a single agent. The agents are alive (`ui/openbot-life.js`): they blink, look around and hop by what they are doing. A picture with its eyes in a file of their own blinks too, one without them only moves. The faces stand by name and do not change places when somebody starts working, and a click on an agent from a server opens the conversation right above the face. OpenBot's own drawings and its logo are never put into the project; the pop-up shows the icon of the OpenBot installed on that computer, taken live. Only its official command is run, and only `list` and `routine list`. Dockyard never opens `%APPDATA%\OpenBot\automation`, where its token is, never turns on Local scripts and starts OpenBot only after a click.
  Agents from another computer come through a connection that the person makes in OpenBot (MCP access) and pastes once in Dockyard Center. This key is the only one of OpenBot that Dockyard keeps: in Windows Credential Manager, never in `config.json`, a log or a page. With it Dockyard asks for the list of agents, and sends an agent only what a person has written in the pop-up and sent with a click or Enter, then asks for the answer. When the person has selected the Chats permission for the connection, Dockyard also reads the main chats of the agents and writes there; they are in memory only, never on the disk or in a log. Nothing else is asked, although the key may allow more. The assistant and other programs have no way to it, and a question for consent is answered only in OpenBot. An agent never asks a person for the key and never sends a real order while testing.
  Small notes by the bar say that an agent has answered, needs a person or has finished. In a main chat OpenBot does not say that an agent needs a person, so there is no such note for what goes there. They are on by default with a switch, and stay away during games and on a full screen.
  Nothing is copied from it, neither code nor texts nor the logo (PolyForm Noncommercial).
- **Notifications:** a pop-up of our own, separate from the calendar, with the list that Windows keeps, by program. A bell next to the clock opens it, on by default with a switch, and so does the button in the calendar. A dot in the colour of the style, or a number, says that something has come since the last look. Windows still shows the banners, and nobody's notification settings are changed.
  What notifications say is private: in memory only, never in a log, in `config.json` or on the disk, and no tool of the assistant gives it. A trial on a real computer prints only counts and error codes, never removes anything and never asks Windows for the permission.
- **Connections (Połączenia)** is where Dockyard is joined with other applications. Only what has no page elsewhere is set there, for now calendars. OpenBot, GitHub, the AI accounts and the player keep their pages in Widgety: here they say in one line how they are, and a button leads there. Nothing is set in two places.
- **Calendars** are read-only, from an iCal address that a person pastes (in Google “Secret address in iCal format”) or after signing in with Google. Whoever knows the address sees the whole calendar, so it is kept only in Windows Credential Manager, never in `config.json`, a log, an event or a page, and the page does not show it again. The same goes for the pass from Google and the name of the account. The id of a Google calendar is often an e-mail address, and our own pages see it only when somebody else's calendar has no other name; it is never written to `config.json`. Events are only in memory. The assistant and other programs have no way to any of it. An agent never asks a person for an address, a pass or the client's file, and never uses real ones while testing.
  Signing in happens in the person's own browser, never in our window, with only two rights: to read the list of calendars and the events. One account. It needs an OAuth client that a maintainer makes ([docs/google-sign-in.md](docs/google-sign-in.md)); the client is never in the repository, and without it the page does not mention signing in. No Google logo.
  Without a calendar the pop-up under the clock looks as it always did.
- **Assistant:** does ordinary things on its own and asks about serious ones (such as those needing an administrator). The voice is from OpenAI, through Codex.
  For managing the computer it has two tools with a closed list of orders, `computer` and `files`. These two ask before turning off the network or the computer, ending a program and touching files outside the person's own folders even when questions are turned off.
  It is not true of `act` and `open`: with questions turned off, the same done by clicking or typing in other programs is not asked about. Do not promise more than that anywhere.
  Other applications connected over MCP are asked about every change these tools make. The whole table is in docs/architecture.md, under “What the assistant can do with the computer”.
- **The assistant's icon** is chosen in the Asystent section from our own drawings (`ui/agent-sign.js`). The usual one is Buddy, a small face; the old glossy ball stays only as the last choice. A person can also choose their own picture, or the icon of another assistant installed on their computer (a closed list in `src/agent_sign.rs`), taken live from that program. Nobody else's logo or drawing is ever put into the project, and pictures never go into a style file. When a picture is missing or broken, Buddy comes back. It moves only under the pointer, while the assistant works and from the voice. The large sphere shown during a conversation is a separate thing.
- **Fans** are off by default. Nobody's agent makes the first speed change on a motherboard: a person does.
- **Other people's designs** may inspire, but nothing is copied from them, above all from paid sets. We write our own.
- **The YouTube Music player** ([Aeri](https://aerimusic.app)) is a separate project with its own authors. Do not copy its code here without asking, although it is GPL-3.0 as well.
- **Work on GitHub:** nothing goes straight to `main`. Every change goes on a branch, through a pull request with the template filled in, the checks and a review, and is squashed into one commit.
  How we treat other people's work is in [docs/maintaining.md](docs/maintaining.md). An agent never merges, declines or answers someone else's pull request without the word of the maintainer it works for.
  The way of working follows [OpenBot](https://github.com/openbot-hub/openbot), but what it wrote is not free to copy (PolyForm Noncommercial).

## Limits adopted while building

These are precautions that have a reason. Change them deliberately.

- The assistant gets only our own MCP tools. A permission question can be answered only with a click, never by voice.
- `computer` and `files` have no shell, no free registry access and no restarting of Explorer. A new order in them needs a `weight`, a row in the table of its tests and a row in docs/architecture.md.
  Files go only through `Homes` in `crates/files/src/judge.rs` and then `Acts`, never straight through `std::fs`.
- We do not read `~/.codex/auth.json` or the `gh` token. GitHub is read-only, through the `gh` program.
  For the same reason Dockyard has no account of its own: changing it in our window (`gh auth switch`) changes it for git and `gh` on the whole computer, and the window says so.
- We do not get around Google's sign-in block in embedded windows, YouTube ads or game protection.
- Our own GitHub window has no Windows layout hints over the maximise button. Win+Z works.

## Building and swapping

```powershell
cargo test --workspace
cargo build --release
powershell -NoProfile -ExecutionPolicy Bypass -File tools\swap.ps1
```

`swap.ps1` finds the running program, stops it, puts the new file in the same place and starts it. With `-Check`
it only says what it would do. There is also `-Folder`, which moves the program elsewhere.

> **Where the program lives.** It runs from `%LOCALAPPDATA%\Programs\Dockyard`, and autostart launches it from there, so swap it without `-Folder`.
> Autostart is a task in the Task Scheduler (`Dockyard-…`), not an entry in `Run`. After moving the program elsewhere, turn Autostart off and on in Dockyard Center: it fixes the path on its own only once the old file is gone.
> Settings are kept separately, in `%APPDATA%\app.polka.launcher`, and stay.

- The person you work for may be using the program right now. Stop it by process number, not every `Dockyard.exe`: the second one is the guard that
  brings the Windows taskbar back after a crash, and `--mcp` may belong to another application.
- Start it through `explorer.exe`, so that it is not a child of the terminal.
- In the Claude app on Windows, the `%APPDATA%` and `HKCU` that tools see are the app's private copy. The real settings
  and autostart are visible only from the user's terminal.

## Updates

- A trial version is called `0.3.0-beta`, then `0.3.0-beta.2`, and comes before `0.3.0`. GitHub marks it as a pre-release. Only a Dockyard that is a trial version itself looks for those; the others see finished ones only.
- `tools\release.ps1` publishes a release, and the program updates itself from Dockyard Center (`src/update.rs`, `src/update/swap.rs`). A release is a maintainer's
  decision: without an explicit request, run the script only with `-Check`.
- Every change that people will notice brings its own notes in `changelog.d`, in English and Polish. Before a release `node tools\notes.mjs collect <version>` moves them to `docs/releases/<version>.md`: English on top, Polish under `## Po polsku`. Without that file the script refuses to publish. Dockyard Center shows the part in its own language.
- The program asks for updates through `gh` with the person's account, so without the GitHub CLI there are none. Where it asks is set in `REPO` in `src/update.rs` and in `$repo` in the script.
- Libraries leave the paths of their sources in the program, together with the name of the Windows account. `release.ps1` shortens them and refuses to publish a file that still has them. A plain `cargo build` does not.
- A version without updates will not get them by itself: the first one has to be put in place with `swap.ps1`.
- The new file is asked `--wersja 0.2.0` and has to answer with its exit code. After the swap the old file stays as a nurse (`src/update/nurse.rs`):
  it waits for the old program to end, starts the new one with `--po <nurse's number>` and waits for a sign that it has shown its first page. Without the sign
  it restores the previous version, and Dockyard Center says so.
- `--wersja` and `--po` are sent by the **previous** version, so both have to work forever. `--wersja` has to stay at the very start of `main`,
  because otherwise the trial would start the whole program.
- `release.ps1` works in a separate copy of `main`, so the project can be changed normally during a release.
- Between the old and the new version the Windows taskbar is visible for a moment: the old version's guard brings it back, and the new one hides it once its pages are up.
- The old file disappears about 45 seconds after start or when Dockyard Center is opened, but only if the new version has already shown a page. If another application's `--mcp` still uses it, it stays until
  next time.
- A debug build checks nothing on its own and does not install anything.

## Checking

The person you work for is using the same computer, so do not move the mouse or type, do not change the volume or the network, do not switch the music
and do not click the power buttons. The look and the clicks are checked by a preview in a windowless browser, with a fake program:

```powershell
node tools\preview\all.mjs
```

With `PREVIEW_LANG=en` the pages are in English; the checks of Polish words then say `BAD`, so look at the pictures.
Without it, `all.mjs` runs all of these, three at once, in about five minutes, and `node tools\preview\all.mjs dock files` only the named ones. What each one printed is in `.preview/all`. GitHub runs the same command on every pull request, and when something is not fine, it keeps that folder and the screenshots for a week.

```powershell
node tools\preview\center.mjs
node tools\preview\center-clicks.mjs
node tools\preview\center-window.mjs
node tools\preview\center-assistant.mjs
node tools\preview\center-weather.mjs
node tools\preview\center-openbot.mjs
node tools\preview\start.mjs
node tools\preview\tips.mjs
node tools\preview\center-links.mjs
node tools\preview\calendar.mjs
node tools\preview\start-icon.mjs
node tools\preview\agent-sign.mjs
node tools\preview\quick.mjs tiles
node tools\preview\quick.mjs mac
node tools\preview\fans.mjs
node tools\preview\update.mjs
node tools\preview\weather.mjs
node tools\preview\limits.mjs
node tools\preview\accounts.mjs
node tools\preview\openbot.mjs
node tools\preview\openbot-talk.mjs
node tools\preview\openbot-life.mjs
node tools\preview\notices.mjs
node tools\preview\github.mjs
node tools\preview\panel.mjs looks
node tools\preview\panel.mjs clicks
node tools\preview\dock.mjs
node tools\preview\dock-side.mjs
node tools\preview\styles.mjs
node tools\preview\island.mjs pill
node tools\preview\island.mjs popups
node tools\preview\island.mjs life
node tools\preview\island.mjs rest
node tools\preview\choice.mjs
node tools\preview\board.mjs
node tools\preview\popups.mjs
node tools\preview\music.mjs looks
node tools\preview\music.mjs clicks
node tools\preview\shift.mjs
node tools\preview\launchpad.mjs
node tools\preview\files.mjs
node tools\preview\files-clicks.mjs
node tools\preview\files-moves.mjs
node tools\preview\files-late.mjs
node tools\preview\files-found.mjs
node tools\preview\files-bin.mjs
node tools\preview\files-side.mjs
```

These use a made-up program and a made-up disk, so they do not see a mismatch between a page and Rust. For Files and Launchpad there is also a trial in real
windows, off the screen, with the real disk and without starting Dockyard: `cargo test --no-run`, then `node tools\preview\real.mjs dockyard` and the same with `macos`.
It works only on files it makes itself (`src/trial.rs`).

Memory is weighed the same way: `node tools\preview\weigh.mjs macos panel-0,panel-1,bar,bar-1,launchpad` (`WAIT=20` for steady numbers), and the processor a living background takes with `node tools\preview\cost.mjs island`. Whether windows made on demand come and go is checked by
`cargo test -p dockyard -- --ignored --exact trial::unused_popups_leave_and_come_back --nocapture`, about 50 seconds, also off the screen. How soon a pop-up is drawn after a click is timed by `trial::how_soon_a_popup_is_there` in the same way; add `--release` for true numbers.

After changing the look of Dockyard Center, refresh the README images: `node tools\preview\readme.mjs` writes them to `docs/images`.

Screenshots go to `.preview/`. To run several at once, give each a different `PREVIEW_PORT`, at least 2 apart. A line with `BAD` or a non-empty list
of errors at the end means trouble. A preview stops after 58 seconds; `PREVIEW_LIMIT=90` gives it more on a busy computer. `PREVIEW_SLOW=4` makes the pages four times slower, which shows what will fail on GitHub's machines. Add every new Rust command to the answers in the script, otherwise the page gets `null`.

| Script | What for |
|---|---|
| `tools\status.ps1` | whether the program works and the Windows taskbar is hidden |
| `tools\measure.ps1` | processes, memory and processor; about 300 MB in all, of which the pages take about 250 MB |
| `tools\idle.ps1` | how many seconds the computer has been idle |
| `tools\screenshot.ps1 file x y width height` | a screenshot of part of the screen; only take our own window |

## Pitfalls

- Nothing may depend on a text that a person sees: it is different in each language. Do not keep a translated text in a `static` either, because the language can change while the program runs.
- After a change of language the windows stay and their pages load again. The script that tells a page its language is fixed when the window is made, so the new one is put in `sessionStorage` (`src/language.rs`).
- No test may call `words::set`: all tests of a crate share one language and run at once. Give the function a parameter instead.
- The fan service always speaks Polish, because it is a separate copy that may be older. `src/fans.rs` translates what comes from it.
- A style reaches a page only after `tidy` in `src/style.rs`. Do not weaken it: files come from strangers. No free CSS, no addresses, no scripts.
- A new layout moves in steps: the page leaves the screen, the window moves, the page comes back. The time to leave is written twice, as `LEAVE` in `src/look.rs` and in `ui/look.js`. Keep both the same.
- A page whose `body` is made of glass and moves needs an empty background on `html` (`ui/popup.css`, `ui/panel.css`). Without it the browser paints the glass on the whole window and it stays still. The computed style of `body` does not show it, only a picture does.
- For people with animations turned off, `ui/theme.css` takes transitions away and does not shorten them. A short `transition-duration` on `*` gives a transition to everything, and then every change of size works one frame late:
  “Show in folder” scrolled one row too little. The space for a dragged file opens in the next frame on purpose (`openSlot` in `ui/bar.js`), because the events of a drag from our own window come all at once.
- A page does not know that its window moves. `follow` in `src/own.rs` tells it, and `ui/behind.js` moves the wallpaper behind the glass. It sets the background of `body` directly: through `--at-x` the browser
  would work out the style of everything in the window again, about 1 ms on every frame. `node tools\preview\real.mjs` times the message.
- A pop-up whose card is lower than its window needs `class="hug"` on `<html>`. Without it the card stays at the bottom of the window, and with the bar at the top it is cut off. It happened to the hidden icons.
- The format of a style file is a promise to other people. Add fields, do not change the meaning of existing ones, and raise `FORMAT` only when an old program would show nonsense.
- There may be several shelf windows (`bar`, `bar-1`…), so events for them need `emit_to` with the right label.
- `Taskbar::raised` says whether the bar really stands at the top. The style alone is not enough: with our bar turned off, pop-ups open above the Windows taskbar.
- Do not call `SHAppBarMessage` in the program. It writes to the first `Shell_TrayWnd` window, which is ours (`src/tray.rs`), and then gives the position as an address in our own memory. Explorer answers “yes” and reserves nothing. `send` in `src/edge.rs` writes straight to the Windows taskbar. A trial from another process does not show this problem.
- Nothing in `crates/files` may delete a person's files for good, also when undoing. The one exception is `Acts::erase`: it takes only what `bin::find` sees in the Recycle Bin, and the Files window calls it after the person's answer. It is not an `Act` on purpose, so the assistant cannot reach it. Windows cannot be trusted with it: for a file larger than the Recycle Bin it reports the flag for recycling and still erases it, even with
  `FOF_WANTNUKEWARNING` (tried on 25 December). So `bin::refuses` counts first (kind of drive, size and limits of the bin, length of paths), and the progress sink is only the second line. Do not replace `IFileOperation` with `std::fs`.
- Do not count on a window being there. Pop-ups, the assistant's island, its glow and the window previews are made on demand and, apart from the pop-ups a person uses, closed when unused (`src/spare.rs`), so `get_webview_window` may give nothing and `emit_to` may reach nobody. A page asks for its state when it loads.
- `PopupTurn` is taken before any other lock and never on the main thread: creating a window waits for that thread. Commands without `async` run on it.
- An open context menu stops the main thread. Creating or destroying a window then waits until the menu closes, so `spare::when_free` comes before taking `PopupTurn`.
- While the pointer is over an element its `title` is empty, because `ui/tips.js` holds it. Do not compare with `title` to find out whether something has changed.
- A window built with a `position` that is on no monitor does not stand there: the window library leaves it out and Windows puts the window in the middle of the person's work. Trials build it hidden, move it and only then show it (`away` in `src/trial.rs`).
- Windows made in advance need `.focused(false)`. Without it WebView2 takes the keyboard from another of our windows, even when the new one is hidden.
- CSS animations start again when an element is hidden and shown or moved in the page. `slowly` in `ui/sky.js` looks for them on every beat for this reason. Taking the list once made the weather icon redraw 279 times a second.
- A message a page posts to WebView2 has to be a string. For an object the window library returns an error, and the browser stops asking the other listeners, ours included.
- While files are dragged out of our window, events for pages wait until the button is let go. The bar's silence does not count then (`files::is_dragging` in `src/taskbar.rs`).
- A change on the disk can take minutes, and a person clicks on in the meantime. Nothing in `ui/files*.js` may act on the selection found after waiting: remember the path first and check it. The made-up disk in `tools/preview/files-disk.mjs` can answer late for this reason.
- `ui/launchpad-order.js` keeps the places of programs that are missing (`keep`). A program can be gone only for the time of its own update.
- `page::window` turns the browser's own shortcuts off (F5, Ctrl+F, Ctrl+P). A page that wants one has to handle it.
- Dockyard does not close or update itself while it copies files (`files::finished`) or installs a program (`install::idle`), but `tools\swap.ps1` stops it at once. Make sure neither is going on before a swap.
- Watching a folder stops Windows from renaming the folders above it. `Acts` lets go of the watched folders for the time of an operation (`watch::step_away`).
- `crates/files` has two more `#[ignore]` tests, which put files of their own through the real Recycle Bin and clean up after themselves.
- The hook in `src/keys.rs` has to answer at once: Windows drops a hook that keeps it waiting, without telling anyone. Do no work in it, only send an order to the other thread.
- `SHEmptyRecycleBinW` in `src/trash.rs` must never get `SHERB_NOCONFIRMATION`: Windows asks, and only a person answers. In test builds it does nothing. The bin answers a drag with LINK, never MOVE, because after MOVE the other program would delete the file itself.
- The window that catches dragged files reaches up to 200 px above the shelf, over other programs. Being over the bin (`overBin` in `ui/bar.js`) has to check the height too: without it a file dropped in a window above the dock went to the bin.
- Windows tells everyone listening to the shell every few seconds that some program was used (number 0x19, not documented). `matters` in `src/trash.rs` skips only that one; without it the bin would be asked for nothing all day.
- A list of shelf items can hold Launchpad in a style that does not show it. Indexes and orders that come from a page count only what is seen, so they go through `pins::place` and `pins::arrange`.
- Winget 1.30 and newer shows how much it has downloaded only when it sees a console, so it runs in a hidden one (`src/install/terminal.rs`). In a pipe it writes only plain lines, and the page would have nothing to show but the stage.
  `Reader` in `crates/agent-api/src/winget.rs` looks for no words, because those depend on the language. What it cannot read stays without a number: do not make one up.
- Windows tells an unpackaged program nothing about new notifications, and the folder with their database stays silent. `Signal` in `src/notices/source.rs` waits for a write in the registry instead. Do not replace it with asking in a loop, and never open the files of that folder.
- No native `<select>`: its list is drawn by Windows in its own style. Use `choice` from `ui/choice.js`.
- Windows are created with `page::window`, so that all pages share one process.
- The GitHub window's own title bar is `decorations(false)` and CSS `app-region: drag`. Buttons in it need `no-drag`.
- The `animation` shorthand in CSS can silence the movement of part of an icon through higher selector weight. It happened in `ui/github.css`.
- A broken field in `config.json` must not take the other settings down with it: see `curve_from_file` in `src/fans.rs`.
- Answers from Rust arrive in any order. In `ui/center.js` `follow` takes care of it, and in `ui/heat.js` the `settled` and `newest` counters.
- Windows does not report the processor temperature without a kernel driver. The card is read through `D3DKMT`, without extras.
- `Dockyard.exe` has several windowless entry points, in this order: `--wersja` and `--opieka`, `--mcp`, `--fans*` and the guard. All of them have to stay before Tauri.
- The fan service is a separate copy of the program in `Program Files` and does not update together with it. After every change in how `crates/fans` or `crates/board` behaves,
  raise `VERSION` in `crates/fans/src/lib.rs`, otherwise people keep the old one, without any warning. Comments alone do not count.
- `build.rs` tells Windows to look for the program's libraries only in `System32`. A DLL of our own next to the program will not load.
- The name of the settings folder and `polka:muzyka` are the program's former name. They stay so that nobody loses their settings.
- The file name `Dockyard-stary-*.exe` is shared by `src/update/swap.rs`, `tools\swap.ps1` and versions already installed, so it stays as it is.
- The project folder can have a very long path. If git says “Filename too long”, add `-c core.longpaths=true`.

## Not yet checked on a real screen

- English: changing the language in the running program, the assistant speaking and listening in English, and Dockyard on a Windows that is not Polish.
- Accounts of GitHub: signing in with a code from start to end, changing between two real accounts, and the same while the pop-up is closed. An agent never does it, because it changes the person's own `gh`.
- Pop-ups kept ready: how much memory they take after a day of use, and Files and Dockyard Center opened from a window built ahead.
- Windows made on demand: a very quick click right after the pointer enters a button, the first window preview after a break, the right-click menu, and typing in one of our windows while the pointer passes over the bar.
- The island: all of it on the real screen. The growing of pop-ups on two monitors and at another scale, the clock under a maximised window, games on the full screen, the pill over the bottom of Start, the ring while real files are copied, and the notes of agents under it.
- The macOS style: full screen, previews over the dock and an Explorer restart.
- The dock at the left and right edge: the space Windows gives it, maximised windows next to it, the previews and the picker beside it, moving it while the program runs, and a second monitor.
- Giving back the empty strip of the hidden Windows taskbar (`src/autohide.rs`, switched off with `ON`): whether the taskbar flashes at the bottom edge, whether the space comes back, and whether the setting returns after a crash and an Explorer restart. It changes the person's own Windows setting, so an agent does not try it without their word.
- Starting with Windows as a task: how soon after signing in the bar comes, and starting before Explorer. Making, finding and deleting such a task was tried, but nobody has signed in with it yet.
- Our own tooltips by the real bar, shelf and dock, and on two monitors of different scales.
- The Windows key pressed twice quickly, or when the computer is busy: whether ours comes instead of the Start menu of Windows.
- The Windows key: whether our menu opens and the Windows one stays closed, Win+E, and a game on the full screen. The rules of the hook are covered by tests, but real keys were never pressed.
- The assistant's tools `computer` and `files`, `close_all` and `minimize_all`, and saving a screenshot: all of them with a real model and on the real computer. The rules are covered by tests with a made-up computer and disk, but no volume, brightness, network, theme, power or program was really changed,
  and it was not seen whether the models choose these tools on their own. Signing out and ending somebody's program were never tried at all.
- The limits: the widget and the pop-up in the running program, a used up limit, an account with an API key, and Gemini at all: nobody has tried `agy usage --json` with a real account.
- More accounts: a real second Codex account was never signed in, with the browser or with a code, and never signed out or removed. Only a made-up Codex was tried. The same goes for adding a Claude account from the limits instead of the Assistant section. An agent never does it, because it needs a person's account.
- Shuffle, repeat and the volume of the player in the music pop-up: Aeri with its switch really on, Spotify, and changing the level of a real player. Only made-up players were tried.
- Installing and updating programs from Dockyard: only questions about the newest versions went to the real winget and GitHub. The progress of a real installation was never seen, only recorded and made-up ones.
- Talking to the agents of a real server: an order, its answer, a further message, an agent that needs a person, the limits of the connection, and the chats of OpenBot read with the Chats permission. Only a made-up server was tried. The notes by the bar on the real screen, and a picture pasted from a real screenshot.
- Signing in with Google: all of it with the real Google. A real client, the page of consent, coming back from the browser, real calendars and events, a sign-in ended by Google, and signing out. Only a made-up Google on this computer was tried.
- Calendars: a real address from Google, Outlook or iCloud, with real events, a changed or reset address, joining a call, and the height of the pop-up on the real screen. Only made-up files and a server on this computer were tried.
- OpenBot on a server: a revoked key and a server that is turned off. With a real address and key the agents were seen on the bar.
- OpenBot: the widget and the pop-up next to a running OpenBot, the list of agents and what they are doing from its real command (only a made-up one was tried), and whether the button brings its window to the front.
- The side panel of Files: plugging in and taking out a real USB drive, a network drive that does not answer, a card reader and a disc drive. Only made-up ones were tried.
- Notifications: the bell and the pop-up on the real screen, removing real ones, the question of Windows about the permission, and opening programs by a click. Only reading was tried on a real computer: counts, times and the signal.
- Files: dragging out to other programs, dropping from outside, the questions Windows asks about conflicts, sharing, and drives other than the system one.
- Launchpad on the real screen: the dock above it, two monitors, opening with the Windows key and with the icon.
- The movement when the layout changes: the bar and the dock leaving and coming back. Checked only in the windowless browser, and the windows themselves only by tests.
- Arranging widgets in the Wygląd section with a real mouse. In the windowless browser it works.
- The Dockyard Center menu (Wygląd, Nakładki, Widgety, Połączenia, Wentylatory, Asystent, Program), and in Asystent: signing in to another account from start to end, downloading speech recognition and choosing a voice.
- The Recycle Bin: deleting for good from the Files window, the question before emptying, its right-click menu, dropping files from the desktop, from Files and from Explorer, what Windows writes next to the cursor, and an Explorer restart. Separators: dragging them and the menus.
- The window of Dockyard Center: opening it from the menu of the bar, Start and the gears, dragging, double-click, resizing, snapping to the edges, its icon on the shelf, and whether a minimised one really rests.
- The new control center with real devices: joining a network, Bluetooth, choosing speakers and microphones, brightness.
- The grid of Launchpad on two monitors of different sizes and with touch.
- A person's own picture on the Start button, from choosing the file to seeing it after a restart.
- A picture as the assistant's icon: choosing one from a program or a file, pasting a real screenshot, and seeing it on the bar, in the conversation and after a restart. Only the icons of installed programs were read for real.
- Changing speeds on motherboard headers, going back to the BIOS and disconnecting during a game. The list of trials is in [docs/fans.md](docs/fans.md).
- The card: whether speeds follow the curve, and whether the card takes its fans back after switching off, a crash and sleep.
- Motherboards other than MSI X670E GAMING PLUS WIFI and cards other than GeForce RTX 5070. Their chips were checked only on fake ones.
- Going back to the previous version after a failed update. The update itself works from the click to the new version running.
- The GitHub window without the Windows title bar: dragging with the mouse, double-click, resizing, minimising.
- Autostart after a real restart, recovery after an Explorer crash, the power buttons.
- Monitors with a scale other than 100%.
- The Win, Win+S, Win+A and Win+N shortcuts when our pop-ups are turned off.
- The microphone slider, permission questions on real windows, controlling games, ending a live conversation after a page crash.
