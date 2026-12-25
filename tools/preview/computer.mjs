// A fake computer for trying out Dockyard Center.
import { look, sleep } from "./preview.mjs";
export const all = Object.fromEntries("bar shelf always start search quick calendar preview weather music github meters assistant autostart".split(" ").map((k) => [k, true]));
const icon = (c) => "data:image/svg+xml," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="${c}"/></svg>`);
export const answers = (parts) => ({ center_state: parts, current_popup: "center", icon: icon("#4a8fe0"), items: ["Kod", "Notatki", "Poczta", "Muzyka", "Pliki"].map((name) => ({ name, target: name })),
  weather: { place: { name: "Przykładowo" }, show_place: true, data: { current: { temperature_2m: 3.4, weather_code: 3, is_day: 1 } } }, place_kept: { place: "Przykładowo", show_place: true }, music_state: { place: "aeri", others: false, places: [{ id: "aeri", name: "Aeri" }, { id: "edge", name: "Microsoft Edge" }, { id: "own", name: "Osobne okno" }], track: { title: "Przykładowy utwór", artist: "Ktoś" } }, load_state: { cpu: 9, cpu_heat: null, memory: { used: 1, total: 2 }, disks: [], gpu: { name: "NVIDIA GeForce RTX 5070", heat: 60, fan: 0 } }, github_news: { on: true, ready: true, latest: { repo: "acme/panel" } } });

/* ---- fans ---- */

export const usual = [[30, 20], [50, 30], [60, 46], [70, 68], [80, 92], [88, 100]];
export const fan = (n, more = {}) => ({ id: `nvidia/0/fan${n}`, name: `Wentylator ${n + 1}`, device: "NVIDIA GeForce RTX 5070", pump: false, min: 30, max: 100, rest: true, speed: 41, rpm: 1200 + n * 60, driven: null, wish: null, curve: usual, sensors: ["nvidia/0/core"], ...more });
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
    for (const fan of rig.fans) Object.assign(fan, on ? { driven: "curve", wish: 45 } : { driven: null, wish: null });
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
      Object.assign(socket, { spinning: true, driven: socket.driven ?? "curve" });
      setTimeout(() => Object.assign(socket, { spinning: false, driven: socket.on ? socket.driven : null }), window.spinFor ?? 6000);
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

/** Opens Dockyard Center with these fans. The fake has to be in place before the page, hence the second load. */
export async function centre(rig = fans(), { scheme = "dark", parts = all, more = {}, height = 630 } = {}) {
  const P = await look("center.html", { ...answers(parts), ...more }, "center", 1096, height, scheme);
  await P.send("Page.addScriptToEvaluateOnNewDocument", { source: `(${rigged})(${JSON.stringify(rig)}, ${JSON.stringify(usual)}, ${JSON.stringify(seen)})` });
  P.log.length = 0; // the first load had no fans
  await P.send("Page.reload"); await sleep(700);
  return P;
}
