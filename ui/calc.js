/** Wynik działania wpisanego w wyszukiwarkę („12,5*8”, „23% z 1450”) albo `null`, gdy to nie działanie. */
export function calculate(text) {
  const source = text.replaceAll(/\s/g, "").replaceAll(",", ".").replaceAll("×", "*").replaceAll("÷", "/").replaceAll(/%(z|of)/gi, "%*");
  if (!/^[\d.+\-*/()%]+$/.test(source) || !/\d[%)]*[+\-*/%]/.test(source)) return null;
  const tokens = source.match(/\d*\.?\d+|[+\-*/()%]/g);
  if (tokens.join("") !== source) return null;
  let at = 0;
  const take = (...wanted) => wanted.includes(tokens[at]) && tokens[at++];

  function atom() {
    if (take("-")) return -atom();
    let value;
    if (take("(")) {
      value = total();
      if (!take(")")) return NaN;
    } else {
      value = Number(tokens[at++]);
    }
    while (take("%")) value /= 100;
    return value;
  }
  function product() {
    let value = atom();
    for (let sign; (sign = take("*", "/")); ) value = sign === "*" ? value * atom() : value / atom();
    return value;
  }
  function total() {
    let value = product();
    for (let sign; (sign = take("+", "-")); ) value = sign === "+" ? value + product() : value - product();
    return value;
  }

  const value = total();
  if (at !== tokens.length || !Number.isFinite(value)) return null;
  return new Intl.NumberFormat("pl", { maximumFractionDigits: 10, useGrouping: false }).format(value);
}
