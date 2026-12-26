/** Szerokości widgetów z poprzedniego uruchomienia. Liczby i napisy przychodzą po kilku sekundach, a bez tej pamięci
 *  cały pasek przestawiałby się przy każdym starcie, także po aktualizacji. */

/** Dłużej nie trzymamy miejsca dla kogoś, kto nie odpowiada. */
const PATIENCE = 20_000;

/** `shape` mówi, dla jakiego paska jest szerokość, a `changed` woła, gdy przestaje się liczyć zapamiętana. */
export function createMemory(key, names, shape, changed) {
  let known = {};
  try {
    known = JSON.parse(localStorage.getItem(key)) ?? {};
  } catch {
    // Zepsuty wpis zastąpi następny.
  }
  const waiting = new Set(names);

  function settle(name) {
    if (waiting.delete(name)) changed();
  }
  setTimeout(() => {
    if (!waiting.size) return;
    waiting.clear();
    changed();
  }, PATIENCE);

  return {
    settle,
    /** Ile miejsca trzymać, zanim przyjdzie prawdziwa treść. `null`: nie wiadomo albo już przyszła. */
    width(name) {
      const [width, mine] = known[name] ?? [];
      return waiting.has(name) && mine === shape(name) && width > 0 ? width : null;
    },
    /** Zapisuje to, co stoi na pasku; `0`: widgetu nie ma. */
    keep(name, width) {
      const next = [Math.round(width * 100) / 100, shape(name)];
      if (waiting.has(name) || String(known[name]) === String(next)) return;
      known[name] = next;
      try {
        localStorage.setItem(key, JSON.stringify(known));
      } catch {
        // Bez miejsca na dysku pasek po prostu ułoży się przy starcie od nowa.
      }
    },
  };
}
