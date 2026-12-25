/** Sześć tygodni od poniedziałku, obejmujących cały miesiąc (`month` liczony od zera). */
export function monthDays(year, month) {
  const first = new Date(year, month, 1);
  const lead = (first.getDay() + 6) % 7;
  return Array.from({ length: 42 }, (_, i) => new Date(year, month, 1 - lead + i));
}
