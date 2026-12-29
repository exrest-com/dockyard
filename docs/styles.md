# Make your own style

A style decides where the bar stands, what lies on it and in which order, how wide the widgets are, and which colours, glass and corners the whole
program uses. Dockyard comes with three: **Dockyard** (a bar at the bottom with a shelf above it), **macOS** (a thin bar at the top and a dock with
the running programs at the bottom) and **Island** (Wyspa: a pill at the top that grows into what you click, and the same dock).

## Without writing anything

1. Open Dockyard Center and go to Look.
2. Pick a style, then drag things on the preview, change widths by the edges of a widget, and set the rest under Colours and glass (Kolory i szkło) and Layout (Układ).
3. Save it under your own name (“Zapisz jako własny”).

The style is now a file. The folder button in the same place opens the folder with it.

## Sharing

One style is one `.json` file. Send it to anyone. They put it in their own styles folder (the same button opens it), and it appears in Dockyard Center.

A style is data only. It cannot run code, load anything from the internet or read anything from the computer, so a style from a stranger is safe to try.
Dockyard skips fields and pieces it does not know and brings numbers back within limits. A file it cannot read, for example with a word where a number belongs,
is listed with the reason, and the other styles keep working. It reads up to 200 files, each up to 64 KB.

To have a style built into the program, open an issue first ([why](../CONTRIBUTING.md#what-you-can-send)). Then add the file to [`styles`](../styles) and to `BUILT_IN` in `src/style.rs`, and open a pull request.

## The file

Start from [`styles/dockyard.json`](../styles/dockyard.json), [`styles/macos.json`](../styles/macos.json) or [`styles/island.json`](../styles/island.json). Every field is optional. What you leave out is as in Dockyard.
Do not name the file `dockyard.json`, `macos.json` or `island.json`, because those names belong to the built-in styles.

```json
{
  "format": 1,
  "name": "Evening",
  "author": "Your name",
  "about": "One line about the style",
  "bar": {
    "edge": "top",
    "look": "strip",
    "island": false,
    "height": 32,
    "left": ["start", "title", "weather", "music", "github", "limits", "openbot"],
    "center": ["apps"],
    "right": ["meters", "tray", "search", "assistant", "status", "notices", "clock"]
  },
  "widths": { "weather": null, "music": 220, "github": 260, "limits": null, "openbot": null },
  "dock": { "apps": true, "side": "bottom", "icon": 44, "zoom": 1.5 },
  "launcher": "launchpad",
  "files": "columns",
  "life": "none",
  "glass": 58,
  "corners": 14,
  "colors": {
    "dark": { "accent": "#3b9bff", "tint": "#141417" },
    "light": { "accent": "#0a6fdc" }
  }
}
```

| Field | Values | What it does |
|---|---|---|
| `format` | `1` | version of this format |
| `name`, `author` | up to 40 characters | shown on the card |
| `about` | up to 120 characters | one line under the name |
| `bar.edge` | `bottom`, `top` | where the bar stands |
| `bar.look` | `islands`, `strip` | separate pieces of glass, or one strip across the screen |
| `bar.island` | `true`, `false` | the bar is gathered into a pill in the middle of the top edge. At rest it shows `bar.center`, and `bar.left` and `bar.right` slide out under the pointer. Pop-ups grow out of it. Works only with `edge` at the top and `look` as a strip; an older Dockyard skips it and shows the whole strip |
| `bar.height` | 28 to 48 | height of the bar. At the bottom only the pieces get lower, because Windows keeps 48 pixels there anyway |
| `bar.left`, `bar.center`, `bar.right` | lists of pieces | what stands where, from left to right |
| `widths.weather` | 64 to 360, or `null` | width of the weather widget; `null` means automatic |
| `widths.music`, `widths.github` | 42, 150 to 480, or `null` | the same; 42 leaves only the picture |
| `widths.limits` | 42, 130 to 360, or `null` | the most the limits may take; with less room they show less, and spare room stays empty. 42 leaves one account, the one closest to its limit |
| `widths.openbot` | 42, 60 to 900, or `null` | the most the agents may take; as many faces are shown as fit, and the rest are counted. 42 leaves one, `null` shows all that fit on the bar |
| `dock.apps` | `true`, `false` | whether running programs stand in the dock. Works only with the bar at the top |
| `dock.side` | `bottom`, `left`, `right` | the edge of the screen where the dock stands. At the left and at the right it is a column under the bar. Works only with `dock.apps`; without it the shelf stays at the bottom |
| `dock.icon` | 24 to 64 | size of the icons on the shelf or in the dock |
| `dock.zoom` | 1 to 2 | how much an icon grows under the mouse |
| `launcher` | `menu`, `launchpad` | what the Windows key opens: the Start menu, or Launchpad with every program on the whole screen. Left out, it is `launchpad` when `dock.apps` is on |
| `files` | `tiles`, `columns` | how our own windows look. `tiles` is the Dockyard look: files as islands with tiles. `columns` is the macOS look: files with a sidebar and columns, coloured window buttons on the left, and the control center and Dockyard Center in the same manner. Left out, it is `columns` when `dock.apps` is on |
| `life` | `none`, `wave`, `aurora`, `light`, `weather` | a living background under the bar and in the pop-ups. `wave` flows while music plays, `weather` shows the real weather. With `islands` only the pop-ups have it. An older Dockyard skips it |
| `glass` | 0 to 100, or `null` | how strongly the glass covers the wallpaper; `null` means the usual strength |
| `corners` | 0 to 20 | how round the corners are |
| `colors.dark`, `colors.light` | see below | colours for the dark and the light Windows theme |
| `accent` | `#rrggbb` | switches, the active program, links |
| `tint` | `#rrggbb` | colour of the glass. Keep it dark in `dark` and light in `light`, because the text does not change |

### Pieces

| Name | What it is |
|---|---|
| `start` | Start button |
| `search` | search button |
| `assistant` | assistant button |
| `apps` | running programs. With `dock.apps` they move to the dock and this place stays empty |
| `weather`, `music`, `github` | widgets |
| `meters` | system load |
| `limits` | how much of the limits of Claude, Codex and Gemini is left. Each person switches it on, and an older Dockyard skips it |
| `openbot` | the agents of OpenBot, what they are doing and what they do next. Switched on and skipped in the same way |
| `tray` | hidden icons |
| `status` | network, sound and battery |
| `notices` | a bell with the notifications of Windows. Each person can switch it off, and an older Dockyard skips it |
| `clock` | time and date |
| `title` | name of the program in use |
| `desktop` | a thin edge that shows the desktop |

Everything except `title` and `desktop` always has a place: a piece you leave out is added at the end of its usual area, and `notices` right before the clock, wherever that stands. Those two appear only when you list them.
Whether a piece is visible is not part of a style. Each person turns pieces on and off in Dockyard Center. The same goes for the picture on the Start button and the grid of Launchpad.

After editing a file by hand, click its card in Dockyard Center to load it again.

Dockyard Center never writes over a file that has an `author`. If you change such a style and save it, you get an unsigned copy next to it, so nobody's name stays
under changes they did not make. Add `author` when your style is ready to share.
