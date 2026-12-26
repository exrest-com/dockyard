/** Język strony. Oba napisy stoją obok siebie: `t("Zamknij", "Close")`. W Ruście robi to crates/words.
 *  W HTML polski jest w treści i atrybutach, a angielski obok: `data-en`, `data-en-title`, `data-en-aria-label`, `data-en-placeholder`.
 *  Język podaje program, zanim strona zacznie się wczytywać (src/language.rs), a po jego zmianie strona wczytuje się od nowa. */
export const english = window.LANGUAGE === "en";
/** Dla dat, godzin i liczb. */
export const locale = english ? "en-GB" : "pl-PL";

export const t = (polish, inEnglish) => (english ? inEnglish : polish);

const rules = new Intl.PluralRules("pl");
const FORMS = { one: 0, few: 1, many: 2, other: 2 };
/** Odmiana po liczbie: `plural(3, ["plik", "pliki", "plików"], ["file", "files"])`. */
export const plural = (count, polish, inEnglish) => (english ? inEnglish[count === 1 ? 0 : 1] : polish[FORMS[rules.select(count)]]);

document.documentElement.lang = english ? "en" : "pl";
if (english) {
  for (const node of document.querySelectorAll("[data-en]")) node.textContent = node.dataset.en;
  for (const name of ["title", "aria-label", "placeholder"]) {
    for (const node of document.querySelectorAll(`[data-en-${name}]`)) node.setAttribute(name, node.getAttribute(`data-en-${name}`));
  }
}
