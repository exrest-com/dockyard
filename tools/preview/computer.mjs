// A fake computer for trying out Dockyard Center.
import { look, sleep, style } from "./preview.mjs";
export const all = Object.fromEntries("bar shelf always trash start search quick calendar launchpad winkey files preview weather music github meters notices assistant autostart".split(" ").map((k) => [k, true]).concat([["fileskey", false], ["limits", false], ["openbot", false]]));
const icon = (c) => "data:image/svg+xml," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="${c}"/></svg>`);
/** What src/limits.rs says: one entry for every account. `more` adds to or replaces the usual options. */
export const limitsOf = (sources, more = {}) => ({ sources: sources.map((one) => ({ kind: one.id.replace(/-\d+$/, ""), on: !/-\d+$/.test(one.id), chosen: false, who: null, usage: null, trouble: null, seen: null, busy: false, ...one })), options: { show: {}, detail: "full", windows: "both", size: "normal", reset: false, name: false, brand: false, apart: true, ...more }, about: null });
/** Programs Dockyard can install or update: everything is here and fresh, except what `more` says. */
export const programs = (more = {}) => ["claude", "codex", "gemini", "openbot", "aeri"].map((id) => ({ id, there: true, can: !["openbot", "aeri"].includes(id), newer: null, busy: false, trouble: null, ...more[id] }));
/** What src/openbot.rs says. Without `more` OpenBot is running, but keeps its agents to itself. */
export const botOf = (more = {}) => ({ installed: true, version: "0.95.0", running: true, scripts: false, agents: null, trouble: null, server: false, ...more });
/** One agent; each routine is its name and the next run, or `false` when it is paused. */
export const agentOf = (name, ...routines) => ({ id: `id-${name}`, name, status: null, since: null, unsure: false, routines: routines.map(([name, next]) => ({ name, active: next !== false, next: next || null })) });
/** One connected calendar, as src/calendars.rs shows it. */
export const calendarOf = (id, name, color, more = {}) => ({ id, name, color, on: true, host: "calendar.google.com", seen: Math.floor(Date.now() / 1000) - 60, busy: false, trouble: null, ...more });
/** The numbers of one account: how much is used and when it renews. */
export const usageOf = (session, week, more = {}) => ({ plan: null, session, week, models: [], hours: 5, days: 7, warning: 75, critical: 90, ...more });
/** How the weather looks: `Options` in src/weather.rs. */
export const sight = (more = {}) => ({ unit: "celsius", beside: "text", details: true, hours: true, days: true, ...more });
export const answers = (parts) => ({ center_state: parts, gauges_state: { cpu: true, memory: true, disk: true, cpu_heat: true, gpu_heat: true }, install_state: programs(), accounts_state: { turn: 1, courses: {} }, limits_state: limitsOf([{ id: "claude", who: "ania@example.com", usage: usageOf({ used: 41, resets: null }, { used: 9, resets: null }) }, { id: "claude-1", who: "praca@example.com" }, { id: "codex", trouble: "signedOut" }, { id: "gemini", trouble: "missing" }]), openbot_state: botOf(), openbot_server: null, openbot_faces: {}, openbot_faces_own: [], openbot_folder: null, agent_apps: [], agent_picture: null, openbot_unread: [], openbot_notices_state: true, notices_sign: { fresh: 2, total: 5, number: false }, calendars_state: { calendars: [], most: 8, google: { ready: false, account: null, step: null, trouble: null, left: 0 } }, calendars_sign_in: null, calendars_sign_in_cancel: null, calendars_sign_out: true, calendar_events: [], language_state: { chosen: "system", now: "pl" }, current_popup: "center", icon: icon("#4a8fe0"), items: ["Kod", "Notatki", "Poczta", "Muzyka", "Pliki"].map((name) => ({ name, target: name, also: name === "Kod" ? ["code.exe"] : [] })),
  groups: [["code.exe", "Kod", true], ["Pliki", "Pliki", false], ["edge.exe", "Edge", false], ["term.exe", "Terminal", false]].map(([target, name, active], i) => ({ target, name, active, windows: [{ id: i + 1, title: name }] })),
  weather: { place: { name: "Przykładowo" }, show_place: true, options: sight(), data: { current: { temperature_2m: 3.4, apparent_temperature: 1, wind_speed_10m: 9, relative_humidity_2m: 80, weather_code: 3, is_day: 1 }, daily: { temperature_2m_min: [-3], temperature_2m_max: [5.4], precipitation_probability_max: [20] } } }, place_kept: { place: "Przykładowo", region: "mazowieckie, Polska", auto: false, show_place: true, options: sight() }, music_state: { place: "aeri", others: false, places: [{ id: "aeri", name: "Aeri" }, { id: "edge", name: "Microsoft Edge" }, { id: "own", name: "Osobne okno" }], track: { title: "Przykładowy utwór", artist: "Ktoś" } }, load_state: { cpu: 9, cpu_heat: null, memory: { used: 1, total: 2 }, disks: [], gpu: { name: "NVIDIA GeForce RTX 5070", heat: 60, fan: 0 } }, github_news: { on: true, ready: true, latest: { repo: "acme/panel" } } });

/* ---- fans ---- */

export const usual = [[30, 20], [50, 30], [60, 46], [70, 68], [80, 92], [88, 100]];
export const fan = (n, more = {}) => ({ id: `nvidia/0/fan${n}`, name: `Wentylator ${n + 1}`, device: "NVIDIA GeForce RTX 5070", pump: false, min: 30, max: 100, rest: true, speed: 41, rpm: 1200 + n * 60, hands: "auto", driven: null, wish: null, curve: usual, sensors: ["nvidia/0/core"], ...more });
export const fans = (more = {}) => ({ on: false, status: "off", trouble: null, installed: false, outdated: false, support: null, sensors: [{ id: "nvidia/0/core", name: "Karta graficzna", heat: 60 }], fans: [fan(0), fan(1)], machine: machine(), ...more });

/** Motherboard and processor; `seen` is a reading from the owner's board. */
export const machine = (more = {}) => ({ on: false, status: "off", trouble: null, game: null, rival: null, missing: null, sensors: [], fans: [], ...more });
/** A motherboard header as Rust reports it: a pump stays at 60% or more, a header without a speed signal at 40% or more. */
export const socket = (n, name, rpm, more = {}) => ({ id: `board/nct6687d/fan${n}`, name, pump: name === "Pompka", known: true, speed: rpm ? 35 : 40, rpm, can: true, min: name === "Pompka" ? 60 : rpm ? 30 : 40, max: 100, manual: false, marked: false, on: false, driven: null, wish: null, curve: usual, sensors: ["cpu/package"], spinning: false, ...more });
export const seen = {
  sensors: [["cpu/package", "Procesor", 55], ["board/nct6687d/heat0", "Procesor według płyty", 55], ["board/nct6687d/heat1", "Płyta główna", 50], ["board/nct6687d/heat2", "Sekcja zasilania", 49], ["board/nct6687d/heat3", "Chipset", 58], ["board/nct6687d/heat4", "Gniazdo procesora", 41], ["board/nct6687d/heat5", "Gniazdo PCIe", 55]].map(([id, name, heat]) => ({ id, name, heat })),
  fans: [["Wentylator procesora", 842], ["Pompka", 0], ["Obudowa 1", 732], ["Obudowa 2", 0], ["Obudowa 3", 0], ["Obudowa 4", 0], ["Obudowa 5", 648], ["Obudowa 6", 0]].map(([name, rpm], i) => socket(i, name, rpm)),
};

/** Fakes the fans_* commands. The page can change `rig` (state), `slow` (delays), `failing` (the curve is not saved) and `refuse` (no permission).
 *  Answers about the state and to saving a curve remember the moment of the question, so a late one is also out of date. */
function rigged(rig, usual, seen) {
  window.rig = rig;
  const { core } = window.__TAURI__, rest = core.invoke, nap = (ms) => new Promise((r) => setTimeout(r, ms));
  const drive = (on) => {
    Object.assign(rig, { on, status: on ? "works" : "off" });
    for (const fan of rig.fans) Object.assign(fan, on ? { driven: "curve", wish: 45, hands: "manual" } : { driven: null, wish: null, hands: "auto" });
  };
  core.invoke = async (name, args) => {
    if (!name.startsWith("fans_")) return rest(name, args);
    window.calls.push([name, structuredClone(args)]);
    const late = window.slow?.[name] ?? 0;
    if (name === "fans_machine") {
      await nap(late);
      if (window.refuse) throw window.refuse;
      if (args.on) Object.assign(rig, { installed: true, outdated: false });
      Object.assign(rig.machine, args.on ? { on: true, status: "works", ...structuredClone(seen) } : { on: false, status: "off", sensors: [], fans: [] });
    }
    if (name === "fans_socket") {
      await nap(late);
      if (window.refuse) throw window.refuse;
      const socket = rig.machine.fans.find(({ id }) => id === args.fan);
      Object.assign(socket, { on: args.on, driven: args.on ? "curve" : null, wish: args.on ? 39 : null });
    }
    if (name === "fans_pump") {
      await nap(late);
      if (window.refuse) throw window.refuse;
      const socket = rig.machine.fans.find(({ id }) => id === args.fan);
      const floor = Math.max(60, socket.min);
      Object.assign(socket, args.on ? { marked: true, pump: true, min: floor } : { marked: false, pump: false, min: 30 });
    }
    if (name === "fans_spin") {
      await nap(late);
      const socket = rig.machine.fans.find(({ id }) => id === args.fan);
      const { wish } = socket;
      Object.assign(socket, { spinning: true, driven: socket.driven ?? "curve", wish: 100 }); // the service gets a flat curve for this time, so it asks for 100%
      setTimeout(() => Object.assign(socket, { spinning: false, driven: socket.on ? socket.driven : null, wish }), window.spinFor ?? 6000);
    }
    if (name === "fans_switch" || name === "fans_remove") {
      await nap(late);
      if (window.refuse) throw window.refuse;
      if (name === "fans_switch") Object.assign(rig, args.on && { installed: true, outdated: false, trouble: null });
      else rig.installed = false;
      drive(Boolean(args?.on));
    }
    if (name === "fans_rule") {
      if (window.failing) throw "Nie udało się zapisać ustawień";
      // `null` means all fans of the card; motherboard headers only by name.
      for (const fan of [...rig.fans, ...rig.machine.fans]) if (args.fan === fan.id || (args.fan === null && rig.fans.includes(fan))) Object.assign(fan, { curve: args.points ?? usual }, args.sensors && { sensors: args.sensors });
    }
    const answer = structuredClone(rig);
    if (name === "fans_state" || name === "fans_rule") await nap(late);
    return answer;
  };
}

/* ---- styles ---- */

/** Fakes the styles_* commands: use, change, save and remove work on `styleRig`, with the same limits as src/style.rs. The page can set `slow` and `refuseStyles`. */
function styled(rig) {
  window.styleRig = rig;
  const { core } = window.__TAURI__, rest = core.invoke, nap = (ms) => new Promise((r) => setTimeout(r, ms));
  const within = (value, low, high) => Math.min(Math.max(value, low), high);
  const usual = { left: ["weather", "music", "github", "limits", "openbot"], center: ["start", "search", "assistant", "apps"], right: ["meters", "tray", "status", "clock"] };
  const tidy = (from) => {
    const style = structuredClone(from), { bar, widths, dock } = style, placed = new Set();
    for (const area of Object.keys(usual)) bar[area] = bar[area].filter((piece) => !placed.has(piece) && placed.add(piece));
    for (const area of Object.keys(usual)) bar[area].push(...usual[area].filter((piece) => !placed.has(piece)));
    if (!placed.has("notices")) for (const area of Object.keys(usual)) if (bar[area].includes("clock")) bar[area].splice(bar[area].indexOf("clock"), 0, "notices");
    bar.height = within(bar.height, 28, 48);
    if (widths.weather !== null) widths.weather = within(widths.weather, 64, 360);
    for (const name of ["music", "github"]) if (widths[name] !== null) widths[name] = widths[name] < 96 ? 42 : within(widths[name], 150, 480);
    for (const name of ["limits", "openbot"]) if ((widths[name] ??= null) !== null) widths[name] = widths[name] < 86 ? 42 : within(widths[name], 130, 360);
    bar.island = Boolean(bar.island) && bar.edge === "top" && bar.look === "strip";
    dock.apps = dock.apps && bar.edge === "top";
    if (!dock.apps || !["left", "right"].includes(dock.side)) dock.side = "bottom";
    style.launcher ??= dock.apps ? "launchpad" : "menu";
    style.files ??= dock.apps ? "columns" : "tiles";
    return style;
  };
  const bare = ({ name, author, about, ...rest }) => JSON.stringify(rest);
  const docked = () => rig.style.dock.apps && rig.parts.bar && rig.parts.shelf;
  const state = () => {
    const base = rig.styles.find(({ id }) => id === rig.base) ?? rig.styles[0];
    return structuredClone({ style: rig.style, base: base.id, changed: bare(base.style) !== bare(rig.style), docked: docked(), styles: rig.styles, broken: rig.broken });
  };
  core.invoke = async (name, args) => {
    if (name === "look") return structuredClone({ style: rig.style, docked: docked(), explorer: rig.style.files });
    if (name === "center_set") rig.parts[args.part] = args.on;
    if (name === "launchpad_grid_kept") return window.calls.push([name]), structuredClone({ grid: rig.grid, top: 0, bottom: rig.parts.shelf ? 76 : 0 });
    if (name === "launchpad_grid") {
      window.calls.push([name, structuredClone(args)]);
      await nap(window.slow?.[name] ?? 5);
      if (window.refuseGrid) throw window.refuseGrid;
      rig.grid = structuredClone(args.grid);
      window.fire("launchpad-grid", structuredClone(rig.grid));
      return structuredClone(rig.grid);
    }
    if (!name.startsWith("styles_")) return rest(name, args);
    window.calls.push([name, structuredClone(args)]);
    if (name === "styles_folder") return null;
    await nap(window.slow?.[name] ?? 0);
    if (window.refuseStyles && name !== "styles_state") throw window.refuseStyles;
    if (name === "styles_use") {
      const entry = rig.styles.find(({ id }) => id === args.id);
      if (!entry) throw "Nie ma już takiego stylu.";
      Object.assign(rig, { base: entry.id, style: structuredClone(entry.style) });
    }
    if (name === "styles_change") rig.style = tidy(args.style);
    if (name === "styles_save") {
      const style = { ...rig.style, name: args.name, author: "", about: "" };
      rig.styles = [...rig.styles.filter(({ own, id }) => !own || id !== args.name), { id: args.name, own: true, style }];
      Object.assign(rig, { base: args.name, style: structuredClone(style) });
    }
    if (name === "styles_remove") {
      if (!rig.styles.some(({ own, id }) => own && id === args.id)) throw "Tego stylu nie da się usunąć.";
      rig.styles = rig.styles.filter(({ id }) => id !== args.id);
    }
    if (name !== "styles_state") window.fire("look", structuredClone({ style: rig.style, docked: docked(), explorer: rig.style.files }));
    return state();
  };
}
/** In English the program gives its own descriptions (src/style.rs). */
const spoken = { dockyard: "Bar at the bottom, shelf above it", macos: "Thin bar at the top, dock at the bottom", island: "A pill at the top that grows into what you click" };
/** A file may leave out the edge of the dock, the pill and the living background; the program always gives them. */
const sided = ({ bar: { edge, look, island = false, ...bar }, dock: { apps, side = "bottom", ...dock }, life = "none", ...rest }) => ({ ...rest, bar: { edge, look, island, ...bar }, dock: { apps, side, ...dock }, life });
const builtIn = () => ["dockyard", "macos", "island"].map((id) => ({ id, own: false, style: { ...sided(style(id)), ...(process.env.PREVIEW_LANG === "en" && { about: spoken[id] }) } }));
/** The state of styles; `base` is the one in use. */
export const styles = ({ base = "dockyard", own = [], broken = [] } = {}) => {
  const all = [...builtIn(), ...own.map(({ id, ...more }) => ({ id, own: true, style: { ...sided(style("dockyard")), author: "", about: "", name: id, ...more } }))];
  return { base, style: structuredClone(all.find(({ id }) => id === base).style), styles: all, broken };
};

/* ---- the assistant ---- */

const PACKAGE = { name: "parakeet", source: "huggingface.co", download: 487_000_000, disk: 1_240_000_000 };
/** The state behind the assistant's settings. */
export const helper = ({ voice = {}, ...more } = {}) => ({
  options: { model: "sonnet", ask_first: true, trust_basic: true, allow_others: false, account: "" },
  accounts: [
    { name: "", email: "ktos@example.com", organization: "Przykładowa firma", plan: "max", logged_in: true, current: true },
    { name: "2", email: "drugie.konto@example.com", organization: null, plan: null, logged_in: true, current: false },
    { name: "3", email: null, organization: null, plan: null, logged_in: false, current: false },
  ],
  links: [{ app: "code", name: "Claude Code", installed: true, connected: true, detail: "" }, { app: "desktop", name: "Aplikacja Claude", installed: true, connected: false, detail: "" }],
  login: { on: false, link: null },
  note: {},
  ...more,
  voice: { installed: true, package: PACKAGE, loading: null, problem: null, voices: [{ name: "Microsoft Paulina", language: "pl-PL" }, { name: "Microsoft David", language: "en-US" }], live: { ready: true, problem: null, login: false, voices: ["marin", "cedar"] }, ...voice,
    options: { engine: "openai", wake: true, phrase: "Hej asystencie", live_voice: "marin", voice: "Microsoft Paulina", rate: 1, read: false, ...voice.options } },
});

/** Fakes the agent_* and voice_* commands and the notes a page leaves for itself. The page can set `deny` (a command refuses) and has `signed` and `loaded`,
 *  which end a sign-in and a download, with a reason when they failed. */
function assisted(rig) {
  window.helperRig = rig;
  const { core } = window.__TAURI__, rest = core.invoke, copy = (value) => structuredClone(value), tell = (kind, more) => window.fire("assistant", { kind, ...copy(more ?? {}) });
  const login = (now) => { rig.login = now; tell("login", now); };
  const does = {
    left_note: async () => ({ ...(await rest("left_note")), ...rig.note }),
    leave_note: ({ note }) => void Object.assign(rig.note, note),
    agent_state: () => ({ messages: [], busy: false, shown: false, ask: null, options: rig.options, ready: true, problem: null, voice: null }),
    agent_set: ({ options }) => void Object.assign(rig.options, options),
    agent_accounts: () => rig.accounts,
    agent_use_account: ({ name }) => rig.accounts.forEach((one) => (one.current = one.name === name)),
    agent_forget_account: ({ name }) => void (rig.accounts = rig.accounts.filter((one) => one.name !== name)),
    agent_login: () => rig.login,
    agent_cancel_login: () => window.signed(),
    agent_add_account: ({ console }) => new Promise((done, failed) => {
      login({ on: true, link: null });
      window.signed = (reason, account) => {
        if (account) rig.accounts = [...rig.accounts.map((one) => ({ ...one, current: false })), { name: "4", email: account, organization: null, plan: console ? null : "pro", logged_in: true, current: true }];
        login({ on: false, link: null });
        if (reason) failed(reason);
        else done(null);
      };
    }),
    agent_connections: () => rig.links,
    agent_connect: ({ app, on }) => { rig.links.find((one) => one.app === app).connected = on; rig.options.allow_others = rig.links.some((one) => one.connected); },
    voice_state: () => rig.voice,
    voice_set: ({ options }) => void (rig.voice.options = options),
    voice_cancel: () => { if (window.loaded) return window.loaded(); rig.voice.loading = null; tell("voice-over"); }, // the download began on another page
    voice_remove: () => { rig.voice.installed = false; rig.voice.options.wake = false; },
    voice_download: () => new Promise((done, failed) => {
      rig.voice.loading = { stage: "downloading", done: 0, total: rig.voice.package.download };
      window.loaded = (reason, installed) => {
        if (installed) { rig.voice.installed = true; rig.voice.options.wake = true; }
        rig.voice.loading = null;
        tell("voice-over");
        if (reason) failed(reason);
        else done(null);
      };
    }),
  };
  core.invoke = async (name, args) => {
    if (!does[name]) return rest(name, args);
    if (name !== "left_note") window.calls.push([name, copy(args)]);
    if (window.deny?.[name]) throw window.deny[name];
    return copy(await does[name](args ?? {})) ?? null;
  };
}

/* ---- weather ---- */

/** Remembers what is chosen in the weather settings, on top of the usual answers. The page can set `slowly` (delays, for a town by its name), `denied` (refusals) and `towns` (what is found). */
export function weathered() {
  const { core } = window.__TAURI__, rest = core.invoke, chosen = {}, nap = (ms) => new Promise((r) => setTimeout(r, ms ?? 0));
  Object.assign(window, { slowly: {}, denied: {}, towns: {} });
  const does = {
    weather: async (args, old = { ...chosen }) => { const base = await rest("weather"); await nap(slowly.weather); return base && { ...base, ...(old.place && { place: old.place }), options: { ...base.options, ...old.options } }; },
    place_kept: async (args, old = { ...chosen }) => { const base = await rest("place_kept"); await nap(slowly.place_kept); return base && { ...base, ...(old.place && { place: old.place.name, region: old.place.region ?? "", auto: Boolean(old.place.auto) }), options: { ...base.options, ...old.options } }; },
    weather_option: async ({ change }) => { calls.push(["weather_option", structuredClone(change)]); await nap(slowly.weather_option); if (denied.weather_option) throw denied.weather_option; chosen.options = { ...chosen.options, ...change }; fire("place"); return null; },
    set_place: async ({ place }) => { calls.push(["set_place", structuredClone(place)]); if (denied.set_place) throw denied.set_place; chosen.place = place; fire("place"); return null; },
    find_place: async ({ query }) => { calls.push(["find_place", query]); await nap(slowly[query]); if (denied.find_place) throw denied.find_place; return (towns[query] ?? []).map(([name, region]) => ({ name, region, latitude: 1, longitude: 2, auto: false })); },
    my_location: async () => { calls.push(["my_location"]); await nap(slowly.my_location); if (denied.my_location) throw denied.my_location; return { name: "Warszawa", region: "", latitude: 52.2, longitude: 21, auto: true }; },
  };
  core.invoke = (name, args) => (does[name] ? does[name](args ?? {}) : rest(name, args));
}

/** What the program answers to the window of Dockyard Center, on a desktop of 2560 by 1440. */
export const CENTER = { own_spot: { monitor: [0, 0], x: 300, y: 200, width: 2560, height: 1440 }, center_maximized: false };
/** `minimise()` and `restore()`: nobody sees the window, and it is back. */
export const seenOrNot = `window.unseen = false; Object.defineProperty(document, "hidden", { get: () => window.unseen });
  for (const [name, unseen] of [["minimise", true], ["restore", false]]) window[name] = () => { window.unseen = unseen; document.dispatchEvent(new Event("visibilitychange")); };`;

/** Opens Dockyard Center with these fans. The fake has to be in place before the page, hence the second load. */
export async function centre(rig = fans(), { scheme = "dark", parts = all, more = {}, width = 1180, height = 800, look: chosen = styles(), assistant = helper() } = {}) {
  const P = await look("center.html", { ...answers(parts), ...CENTER, ...more }, "center-window", width, height, scheme);
  await P.send("Page.addScriptToEvaluateOnNewDocument", { source: `(${rigged})(${JSON.stringify(rig)}, ${JSON.stringify(usual)}, ${JSON.stringify(seen)}); (${styled})(${JSON.stringify({ ...chosen, parts: { ...parts }, grid: { icon: null, cols: null, rows: null } })}); (${assisted})(${JSON.stringify(assistant)}); (${weathered})(); ${seenOrNot}` });
  P.log.length = 0; // the first load had no fans
  await P.go(null, 700);
  return P;
}
