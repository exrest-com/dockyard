/** Kolejność w Launchpadzie: programy i foldery. Same rachunki na listach, bez strony, i zawsze nowa lista zamiast zmiany starej.
 *  Pozycja to program `{ key, target }` albo folder `{ key, name, items: target[] }`. `key` rozróżnia je na stronie i nie trafia do zapisu. */
let made = 0;
export const program = (target) => ({ key: target, target });
const group = (name, items) => ({ key: `folder-${++made}`, name, items });

/** Folder bez ikon znika, a z jedną ikoną ustępuje jej miejsca. */
export const tidy = (slots) => slots.flatMap((slot) => (!slot.items || slot.items.length > 1 ? [slot] : slot.items.map(program)));

/** Zapisana kolejność bez programów, których już nie ma i bez powtórzeń; nowe stają na końcu, tak jak idą w `apps`. */
export function settle(saved, apps) {
  const left = new Set(apps.map(({ target }) => target));
  const known = saved.flatMap((slot) => {
    if (!slot.items) return left.delete(slot.target) ? [program(slot.target)] : [];
    const items = slot.items.filter((target) => left.delete(target));
    return [slot.key ? { ...slot, items } : group(slot.name, items)];
  });
  return [...tidy(known), ...[...left].map(program)];
}

/** Widoczny układ bez kluczy strony. */
export const bare = (slots) => tidy(slots).map(({ target, name, items }) => (items ? { name, items } : { target }));

/** Układ do zapisu: to, co widać (`seen`), i programy, których teraz nie ma, tam, gdzie stały w poprzednim zapisie (`old`).
 *  Program bywa nieobecny tylko na chwilę, na przykład w trakcie aktualizacji, i ma wrócić na swoje miejsce. */
export function keep(old, seen) {
  const next = seen.map((slot) => (slot.items ? { ...slot, items: [...slot.items] } : slot));
  const place = (targets) => next.findLastIndex((slot) => targets.some((target) => slot.target === target || slot.items?.includes(target)));
  let before = [];
  for (const slot of old) {
    const all = [...new Set(slot.items ?? [slot.target])];
    const gone = all.filter((target) => place([target]) < 0);
    const here = all.filter((target) => !gone.includes(target));
    const folder = next.find(({ items }) => items && here.some((target) => items.includes(target)));
    if (gone.length && folder) folder.items.push(...gone);
    else if (gone.length && here.length === 1) next[place(here)] = { name: slot.name, items: all }; // folder, z którego widać jedną ikonę
    else if (gone.length) next.splice(place(here.length ? here : before) + 1, 0, slot.items ? { name: slot.name, items: gone } : slot);
    before = all;
  }
  return next;
}

/** Przestawia pozycję z `from` na `to`, liczone bez niej samej. */
export function move(list, from, to) {
  const next = list.toSpliced(from, 1);
  next.splice(to, 0, list[from]);
  return next;
}

/** Program upuszczony na inny program tworzy z nim folder, a upuszczony na folder dokłada się do niego. */
export const join = (slots, target, onto) =>
  slots.filter(({ key }) => key !== target).map((slot) => {
    if (slot.key !== onto) return slot;
    return slot.items ? { ...slot, items: [...slot.items, target] } : group("Folder", [slot.target, target]);
  });

/** Program wyjęty z folderu staje zaraz za nim. */
export const pull = (slots, folder, target) =>
  slots.flatMap((slot) => (slot.key !== folder ? [slot] : [{ ...slot, items: slot.items.filter((item) => item !== target) }, program(target)]));

export const edit = (slots, folder, change) => slots.map((slot) => (slot.key === folder ? { ...slot, ...change } : slot));
