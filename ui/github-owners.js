/** Organizacje dodane ręcznie i przypięte repozytoria. Strona pyta o nie dopiero, gdy są potrzebne. */
import { invoke } from "./common.js";

const FRESH = 60_000; // młodsze dane są dość świeże, żeby nie pytać drugi raz

/** Odpowiedź, o którą pytamy raz, i co z niej zostało. `changed` woła się po każdej zmianie. */
function shelf(load, changed) {
  const kept = new Map(); // klucz → { data, trouble, at, asked }
  const ask = async (key) => {
    const entry = kept.get(key) ?? {};
    if (entry.asked) return;
    const asked = {}; // inne pytanie albo zapomnienie w międzyczasie unieważnia tę odpowiedź
    kept.set(key, { ...entry, asked });
    let next;
    try {
      next = { data: await load(key), at: Date.now() };
    } catch (trouble) {
      next = { data: entry.data, trouble, at: Date.now() };
    }
    if (kept.get(key)?.asked !== asked) return;
    kept.set(key, next);
    changed();
  };
  return {
    /** To, co wiadomo teraz; o nieznane albo nieświeże pyta w tle. */
    get(key = "") {
      const entry = kept.get(key);
      if (!entry || (!entry.asked && Date.now() - entry.at > FRESH)) ask(key);
      return kept.get(key) ?? {};
    },
    know: (key) => kept.get(key ?? "")?.data ?? null,
    set: (key, data) => kept.set(key ?? "", { data, at: Date.now() }),
    again: (key = "") => ask(key),
    clear: () => kept.clear(),
  };
}

export function makeOwners(changed) {
  const visits = shelf((login) => invoke("github_visit", { login }), changed);
  const pins = shelf(async () => new Map(await invoke("github_pinned")), changed);
  const ownerOf = (name) => name.split("/")[0];
  const lists = () => pins.know() ?? new Map();

  return {
    visits,
    pins,
    /** Przypięte u jednego właściciela, a bez niego u wszystkich, każde raz. */
    pinned(owner) {
      const all = owner ? lists().get(owner) ?? [] : [...lists().values()].flat();
      return all.filter((repo, at) => all.findIndex(({ name }) => name === repo.name) === at);
    },
    /** Przypina albo odpina. Bez wybranego właściciela liczy się ten, do którego repozytorium należy. */
    async pin(repo, on, owner) {
      const before = new Map(lists());
      const where = on ? [owner || ownerOf(repo.name)] : [...before.keys()].filter((key) => (!owner || key === owner) && before.get(key).some(({ name }) => name === repo.name));
      const next = new Map(before);
      for (const key of where) next.set(key, [...(before.get(key) ?? []).filter(({ name }) => name !== repo.name), ...(on ? [repo] : [])]);
      pins.set("", next);
      changed();
      try {
        for (const key of where) await invoke("github_pin", { owner: key, names: next.get(key).map(({ name }) => name) });
      } catch (reason) {
        pins.set("", before);
        changed();
        throw reason;
      }
    },
    clear() {
      visits.clear();
      pins.clear();
    },
  };
}
