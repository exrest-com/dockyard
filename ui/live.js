/** Rozmowa na żywo: mikrofon i głos asystenta płyną wprost między tą stroną a OpenAI (WebRTC), a przeglądarka
 *  usuwa echo głośników. Strona jest w oknie poświaty, bo ono nigdy nie zabiera fokusu. Kiedy rozmawiać, mówi src/live.rs. */
import { invoke, listen } from "./common.js";
import { t } from "./words.js";

const { emit } = window.__TAURI__.event;
const BEAT = 40; // ms między pomiarami głośności
const AUDIBLE = .012; // cichszy dźwięk to szum, a nie mowa
const HEARD = .02; // to samo dla mikrofonu, w którym zostaje trochę szumu
const PAUSE = 450; // ms; krótsza cisza to przerwa między słowami
const HUSHED = 900; // ms; po takiej ciszy uciszona odpowiedź się skończyła i słychać następną
const UNHEARD = 3000; // ms; tyle czekamy na odpowiedź, która przy wyciszaniu jeszcze nie zabrzmiała
const CUT_IN = 160; // ms mowy, po których wiadomo, że człowiek wchodzi w słowo, a nie kaszle
const ECHO = .3; // tyle głosu asystenta mogłoby wrócić z głośników mimo usuwania echa
const YIELD = 2000; // ms; dłużej nie ustępujemy: to albo OpenAI już umilkło, albo w mikrofonie słychać muzykę
const ASIDE = .12; // głośność asystenta, gdy człowiek mówi razem z nim
const LOST = 5000; // ms; krótsze zaniki sieci połączenie naprawia samo

const reasons = {
  NotAllowedError: t("Windows nie pozwala używać mikrofonu. Włącz go w Ustawieniach systemu: Prywatność i zabezpieczenia → Mikrofon.", "Windows does not allow the microphone. Turn it on in Settings: Privacy & security → Microphone."),
  NotFoundError: t("Nie znalazłem mikrofonu. Podłącz go i spróbuj jeszcze raz.", "No microphone found. Connect one and try again."),
  NotReadableError: t("Mikrofon jest zajęty albo nie odpowiada. Zamknij program, który go używa, i spróbuj jeszcze raz.", "The microphone is busy or not responding. Close the program using it and try again."),
};
const BROKEN = t("Połączenie z OpenAI zostało przerwane. Sprawdź internet i spróbuj jeszcze raz.", "The connection to OpenAI was lost. Check your internet and try again.");

let call = null; // bieżąca rozmowa; spóźnione wieści od poprzedniej rozpoznajemy po tym, że to już nie ona

/** Miernik głośności strumienia, 0–1. */
function meter(sound, stream) {
  const node = sound.createAnalyser();
  node.fftSize = 1024;
  sound.createMediaStreamSource(stream).connect(node);
  const wave = new Float32Array(node.fftSize);
  return () => {
    node.getFloatTimeDomainData(wave);
    return Math.sqrt(wave.reduce((sum, v) => sum + v * v, 0) / wave.length);
  };
}
/** Zwykła mowa ma wypełniać skalę, a szept być widoczny. */
const visible = (loudness) => (loudness < .004 ? 0 : Math.min(1, (loudness * 7) ** .6));

const show = (level) => emit("agent", { kind: "level", level });

function close(ended = call) {
  if (!ended || ended !== call) return;
  call = null;
  clearInterval(ended.beat);
  clearTimeout(ended.lost);
  ended.stream?.getTracks().forEach((track) => track.stop());
  ended.link.close();
  ended.sound.close();
  ended.voice.srcObject = null;
  show(0);
}

function fail(mine, message) {
  if (mine !== call) return;
  close(mine);
  invoke("live_failed", { talk: mine.talk, message });
}

/** Mierzy obie strony i mówi, kiedy słychać asystenta, a kiedy człowieka. */
function measure(mine) {
  let speaking = false;
  let hearing = false;
  let oursAt = -Infinity;
  let over = 0; // ile człowiek mówi już razem z asystentem
  let yielded = false; // już ustąpiliśmy i czekamy na ciszę w mikrofonie
  mine.beat = setInterval(() => {
    const now = performance.now();
    const theirs = mine.theirs?.() ?? 0;
    const ours = mine.ours();
    if (theirs > AUDIBLE) {
      mine.theirsAt = now;
      if (mine.hushed) mine.sounded = true;
    }
    if (ours > HEARD) oursAt = now;
    // Stop przed pierwszym dźwiękiem też ma uciszyć, więc sama cisza od razu nie wystarcza.
    if (mine.hushed && (mine.sounded ? now - mine.theirsAt > HUSHED : now - mine.hushedAt > UNHEARD)) hush(mine, false);
    const spoken = now - oursAt < PAUSE;
    // OpenAI samo przestaje mówić, gdy usłyszy człowieka, ale po dobrej sekundzie. Tu ustępujemy mu od razu,
    // a po fałszywym alarmie głos po prostu wraca.
    const together = now - mine.theirsAt < PAUSE && ours > Math.max(HEARD, theirs * ECHO);
    over = together ? over + BEAT : Math.max(0, over - BEAT);
    yielded &&= spoken;
    if (mine.aside ? !spoken || now - mine.asideAt > YIELD : over >= CUT_IN && !yielded) {
      aside(mine, !mine.aside);
      yielded = true;
    }
    const audible = !mine.hushed && !mine.aside && now - mine.theirsAt < PAUSE;
    if (audible !== speaking || spoken !== hearing) {
      invoke("live_sound", { talk: mine.talk, speaking: (speaking = audible), hearing: (hearing = spoken) });
    }
    // Dopóki mikrofon jest wyciszony, słucha ten komputer i to on pokazuje głośność.
    if (mine.on || speaking) show(visible(speaking ? theirs : ours));
  }, BEAT);
}

/** Ścisza asystenta, dopóki człowiek mówi. */
function aside(mine, on) {
  mine.aside = on;
  mine.asideAt = performance.now();
  mine.voice.volume = on ? ASIDE : 1;
}

function hush(mine, hushed) {
  if (!mine) return;
  mine.hushed = mine.voice.muted = hushed;
  // Dźwięk sprzed chwili liczy się jako usłyszany: to tę odpowiedź uciszamy.
  [mine.sounded, mine.hushedAt] = [mine.theirsAt > performance.now() - HUSHED, performance.now()];
}

/** Mikrofon startuje wyciszony; włącza go program, gdy OpenAI ma zacząć słuchać. */
function mic(on) {
  if (!call) return;
  call.on = on;
  call.stream?.getTracks().forEach((track) => (track.enabled = on));
  if (!on) show(0);
}

async function open({ talk }) {
  if (call?.talk === talk) return; // z polecenia i z pytania po wczytaniu
  close();
  const mine = (call = { talk, theirsAt: -Infinity, link: new RTCPeerConnection(), sound: new AudioContext(), voice: new Audio() });
  const { link, sound, voice } = mine;
  voice.autoplay = true;
  link.ontrack = ({ streams, track }) => {
    const stream = streams[0] ?? new MediaStream([track]);
    voice.srcObject = stream;
    voice.play().catch(() => fail(mine, t("Nie udało się odtworzyć głosu asystenta. Sprawdź głośniki i spróbuj jeszcze raz.", "The assistant's voice could not be played. Check the speakers and try again.")));
    mine.theirs = meter(sound, stream);
  };
  link.onconnectionstatechange = () => {
    clearTimeout(mine.lost);
    if (mine !== call) return;
    if (link.connectionState === "connected" && !mine.beat) {
      measure(mine);
      invoke("live_ready", { talk });
    }
    if (link.connectionState === "failed") fail(mine, BROKEN);
    if (link.connectionState === "disconnected") mine.lost = setTimeout(() => fail(mine, BROKEN), LOST);
  };
  try {
    const audio = { echoCancellation: true, noiseSuppression: true, autoGainControl: true, channelCount: 1 };
    const stream = await navigator.mediaDevices.getUserMedia({ audio });
    if (mine !== call) return stream.getTracks().forEach((track) => track.stop());
    mine.stream = stream;
    mine.ours = meter(sound, stream);
    const [track] = stream.getAudioTracks();
    track.onended = () => fail(mine, reasons.NotFoundError); // odłączony w trakcie
    track.enabled = Boolean(mine.on);
    link.addTrack(track, stream);
    link.createDataChannel("oai-events"); // bez niego OpenAI nie przyjmie połączenia
    await link.setLocalDescription(await link.createOffer());
    // Nie czekamy na własne adresy: OpenAI ma publiczny i to my nawiązujemy z nim połączenie.
    if (mine === call) await invoke("live_offer", { talk, sdp: link.localDescription.sdp });
  } catch (reason) {
    fail(mine, reasons[reason?.name] ?? `${t("Nie udało się zacząć rozmowy", "The conversation could not start")}: ${reason?.message ?? reason}`);
  }
}

async function accept({ talk, sdp }) {
  const mine = call;
  if (mine?.talk !== talk) return; // odpowiedź na ofertę poprzedniej rozmowy
  try {
    await mine?.link.setRemoteDescription({ type: "answer", sdp });
  } catch {
    fail(mine, BROKEN);
  }
}

/** Pierwsze połączenie w życiu strony powstaje prawie sekundę, następne od razu, więc robimy je na zapas. */
const warm = () => {
  if (!call && !warm.done) new RTCPeerConnection().close();
  warm.done = true;
};

const on = {
  open,
  close: () => close(),
  answer: accept,
  mic: ({ on }) => mic(on),
  hush: () => hush(call, true),
  unhush: () => hush(call, false),
};
await listen("live", ({ payload }) => on[payload.kind]?.(payload));
listen("agent", ({ payload: { kind, phase, shown } }) => {
  if ((kind === "voice" && phase !== "off") || (kind === "window" && shown)) warm();
});
const talk = await invoke("live_call");
if (talk) open({ talk });
invoke("agent_state").then(({ voice, shown }) => (shown || voice?.phase !== "off") && warm());
