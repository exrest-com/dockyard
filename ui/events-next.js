/** Następne wydarzenie dla dymka zegara. Bez połączonego kalendarza o nic nie pyta.
 *  `createNext()` oddaje funkcję: chwila → gotowe zdanie albo nic. */
import { day, events, next } from "./agenda.js";
import { invoke, listen } from "./common.js";

export function createNext() {
  let list = [];
  let today = 0; // dzień, z którego są te wydarzenia
  let on = false;
  let turn = 0;

  async function ask() {
    const mine = (turn += 1);
    const date = day(new Date());
    today = +date;
    const found = on ? await events(date, day(date, 1)).catch(() => []) : [];
    if (mine === turn) list = found;
  }

  function take(view) {
    on = Boolean(view?.calendars.some(({ on }) => on));
    ask();
  }

  let told = false; // zdarzenie jest nowsze od pierwszego odczytu
  listen("calendars", ({ payload }) => {
    told = true;
    take(payload);
  });
  invoke("calendars_state").then((view) => told || take(view), () => {});

  return (now) => {
    if (on && +day(now) !== today) ask(); // minęła północ
    return next(list, now);
  };
}
