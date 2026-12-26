/** Bez wielkości liter i polskich znaków, żeby „lodz” znalazło „Łódź”. */
export const plain = (text) =>
  text.toLowerCase().replaceAll("ł", "l").normalize("NFD").replace(/\p{M}/gu, ""); // litera, bez tłumaczenia

export const byName = (a, b) => a.name.localeCompare(b.name, "pl", { sensitivity: "base" });

/** Pozycje pasujące wszystkimi słowami; najpierw te, których nazwa zaczyna się od zapytania. */
export function best(list, query, limit = Infinity) {
  const wanted = plain(query).trim();
  const words = wanted.split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  const rank = (name) =>
    name.startsWith(wanted) ? 0 : words.every((word) => ` ${name}`.includes(` ${word}`)) ? 1 : 2;
  return list
    .map((item) => ({ item, name: plain(item.name), all: plain(`${item.name} ${item.words ?? ""}`) }))
    .filter(({ all }) => words.every((word) => all.includes(word)))
    .sort((a, b) => rank(a.name) - rank(b.name) || a.name.length - b.name.length)
    .slice(0, limit)
    .map(({ item }) => item);
}
