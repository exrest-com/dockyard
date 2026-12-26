/** Organizacje dodane ręcznie i przypięte repozytoria. Strona pyta o nie dopiero, gdy są potrzebne. */
import { invoke } from "./common.js";

const FRESH = 60_000; // młodsze dane są dość świeże, żeby nie pytać drugi raz

/** Odpowiedź, o którą pytamy raz, i co z niej zostało. `changed` woła się po każdej zmianie. */
function shelf(load, changed) {
  const kept = new Map(); // klucz → { data, trouble, at, asked }
  const ask = async (key) => {
    const entry = kept.get(key) ?? {};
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
    get(key = "", fresh = FRESH) {
      const entry = kept.get(key);
      // Po nieudanym pytaniu nie ma czego długo trzymać.
      if (!entry || (!entry.asked && Date.now() - entry.at > (entry.trouble ? Math.min(fresh, FRESH) : fresh))) ask(key);
      return kept.get(key) ?? {};
    },
    know: (key = "") => kept.get(key)?.data ?? null,
    /** Zmiana po naszej stronie. Trwające pytanie już jej nie nadpisze. */
    set: (key, data, at = Date.now()) => kept.set(key, { data, at }),
    asks: (key = "") => Boolean(kept.get(key)?.asked),
    /** Pyta od nowa, także gdy poprzednie pytanie jeszcze trwa: jego odpowiedź jest sprzed zmiany. */
    again: (key = "") => ask(key),
    clear: () => kept.clear(),
  };
}

export function makeOwners(changed) {
  const visits = shelf((login) => invoke("github_visit", { login }), changed);
  const pins = shelf(async () => new Map(await invoke("github_pinned")), changed);
  const ownerOf = (name) => name.split("/")[0];
  const lists = () => pins.know() ?? new Map();
  const has = (list, name) => list.some((repo) => repo.name === name);
  /** Zmienia u jednego właściciela jeden wpis, a o reszcie nie rozstrzyga. */
  const put = (key, change) => {
    pins.set("", new Map(lists()).set(key, change(lists().get(key) ?? [])));
    changed();
  };

  return {
    visits,
    pins,
    /** Przypięte u jednego właściciela, a bez niego u wszystkich, każde raz. */
    pinned(owner) {
      const all = owner ? lists().get(owner) ?? [] : [...lists().values()].flat();
      return all.filter((repo, at) => all.findIndex(({ name }) => name === repo.name) === at);
    },
    /** Bez listy właściciela nie wiadomo, czy to repozytorium nie jest już u niego przypięte. */
    canPin: (repo, owner) => lists().has(owner || ownerOf(repo.name)),
    /** Przypina albo odpina. Bez wybranego właściciela liczy się ten, do którego repozytorium należy. */
    async pin(repo, on, owner) {
      const { name } = repo;
      const where = on ? [owner || ownerOf(name)] : [...lists().keys()].filter((key) => (!owner || key === owner) && has(lists().get(key), name));
      const late = pins.asks(); // to pytanie właśnie przepada, a mogło dotyczyć kogoś nowego na liście
      const without = (list) => list.filter((each) => each.name !== name);
      try {
        for (const key of where) {
          const before = lists().get(key);
          if (!before || has(before, name) === on) continue;
          const at = before.findIndex((each) => each.name === name);
          const entry = before[at] ?? { ...repo, saved: name }; // zapisane mogło być jeszcze pod dawną nazwą
          put(key, (list) => (on ? [...list, entry] : without(list)));
          await invoke("github_pin", { owner: key, name, saved: entry.saved, on }).catch((reason) => {
            // W międzyczasie mogło się zmienić konto, a wtedy nie ma czego cofać.
            if (lists().has(key)) put(key, (list) => (on ? without(list) : list.toSpliced(at, 0, entry)));
            throw reason;
          });
        }
      } finally {
        if (late) pins.again();
      }
    },
    /** Nowa kolejność u jednego właściciela. Nazwane idą na początek, reszta za nimi. */
    async arrange(owner, names) {
      const place = ({ name }) => (names.includes(name) ? names.indexOf(name) : names.length);
      const before = lists().get(owner) ?? [];
      const late = pins.asks(); // jak przy przypinaniu
      put(owner, (list) => list.toSorted((a, b) => place(a) - place(b)));
      try {
        await invoke("github_arrange_pins", { owner, names });
      } catch (reason) {
        if (lists().has(owner)) put(owner, () => before);
        throw reason;
      } finally {
        if (late) pins.again();
      }
    },
    clear() {
      visits.clear();
      pins.clear();
    },
  };
}
