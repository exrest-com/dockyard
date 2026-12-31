//! Cała rozmowa od oferty do dźwięku w obie strony, z drugą stroną na niby. Bez mikrofonu, głośnika i internetu.

use call::{link, sound::{Devices, Ear, Mouth}, Call, Event};
use opus_pure::{Application, OpusDecoder, OpusEncoder, MAX_PACKET_BYTES};
use std::{
    sync::{atomic::{AtomicBool, Ordering::SeqCst}, mpsc::{channel, Receiver}, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use webrtc::{
    api::media_engine::MIME_TYPE_OPUS,
    media::Sample,
    peer_connection::sdp::session_description::RTCSessionDescription,
    rtp_transceiver::rtp_codec::RTCRtpCodecCapability,
    track::track_local::track_local_static_sample::TrackLocalStaticSample,
};

const LIMIT: Duration = Duration::from_secs(15);

/// Ton o tej częstotliwości, tak głośny jak zwykła mowa.
fn tone(pitch: f32, rate: f32, from: usize, count: usize) -> Vec<f32> {
    (from..from + count).map(|i| 0.25 * (i as f32 * pitch * std::f32::consts::TAU / rate).sin()).collect()
}

/// Ile razy na sekundę dźwięk przechodzi przez zero w górę.
fn pitch(samples: &[f32], rate: f32) -> f32 {
    samples.windows(2).filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0).count() as f32 * rate / samples.len() as f32
}

struct Fake {
    played: Arc<Mutex<Vec<i16>>>,
    echo_free: bool,
}

/// Oddaje tyle, ile czasu minęło, jak prawdziwy mikrofon.
struct FakeEar {
    began: Instant,
    given: usize,
    echo_free: bool,
}

struct FakeMouth {
    began: Instant,
    written: usize,
    played: Arc<Mutex<Vec<i16>>>,
}

impl Devices for Fake {
    fn ear(&mut self) -> Result<Box<dyn Ear>, String> {
        Ok(Box::new(FakeEar { began: Instant::now(), given: 0, echo_free: self.echo_free }))
    }
    fn mouth(&mut self) -> Result<Box<dyn Mouth>, String> {
        Ok(Box::new(FakeMouth { began: Instant::now(), written: 0, played: self.played.clone() }))
    }
    fn moved(&mut self) -> bool {
        false
    }
    fn wait(&mut self) {
        thread::sleep(Duration::from_millis(5));
    }
}

impl Ear for FakeEar {
    fn read(&mut self, samples: &mut Vec<f32>) -> Result<(), String> {
        let due = (self.began.elapsed().as_secs_f64() * 16_000.0) as usize;
        samples.extend(tone(400.0, 16_000.0, self.given, due - self.given));
        self.given = due;
        Ok(())
    }
    fn is_echo_free(&self) -> bool {
        self.echo_free
    }
}

impl Mouth for FakeMouth {
    fn waiting(&mut self) -> Result<usize, String> {
        let gone = (self.began.elapsed().as_secs_f64() * 48_000.0) as usize;
        if gone > self.written {
            (self.began, self.written) = (Instant::now(), 0);
            return Ok(0);
        }
        Ok(self.written - gone)
    }
    fn write(&mut self, samples: &[i16]) -> Result<(), String> {
        self.written += samples.len();
        self.played.lock().unwrap().extend(samples);
        Ok(())
    }
}

/// Druga strona: odpowiada na ofertę, zapamiętuje to, co słyszy, i mówi, gdy `talks`.
struct Peer {
    heard: Arc<Mutex<Vec<f32>>>,
    channel: Arc<AtomicBool>,
    talks: Arc<AtomicBool>,
    end: Option<tokio::sync::oneshot::Sender<()>>,
}

fn peer(offer: String) -> (Peer, String) {
    let (tell, answer) = channel();
    let (end, ended) = tokio::sync::oneshot::channel();
    let mut peer = Peer { heard: Arc::default(), channel: Arc::default(), talks: Arc::default(), end: None };
    let (heard, open, talks) = (peer.heard.clone(), peer.channel.clone(), peer.talks.clone());
    thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async move {
            let link = link::connection().await.unwrap();
            link.on_data_channel(Box::new(move |channel| {
                open.store(channel.label() == "oai-events", SeqCst);
                Box::pin(async {})
            }));
            link.on_track(Box::new(move |track, _, _| {
                let heard = heard.clone();
                Box::pin(async move {
                    tokio::spawn(async move {
                        let mut decoder = OpusDecoder::new(16_000, 1).unwrap();
                        while let Ok((packet, _)) = track.read_rtp().await {
                            let mut sound = [0.0; 1920];
                            if let Ok(count) = decoder.decode(&packet.payload, 1920, &mut sound) {
                                heard.lock().unwrap().extend(&sound[..count]);
                            }
                        }
                    });
                })
            }));
            let codec = RTCRtpCodecCapability { mime_type: MIME_TYPE_OPUS.into(), clock_rate: 48_000, channels: 2, ..Default::default() };
            let voice = Arc::new(TrackLocalStaticSample::new(codec, "voice".into(), "peer".into()));
            link.add_track(voice.clone()).await.unwrap();
            link.set_remote_description(RTCSessionDescription::offer(offer).unwrap()).await.unwrap();
            let mut gathered = link.gathering_complete_promise().await;
            let sdp = link.create_answer(None).await.unwrap();
            link.set_local_description(sdp).await.unwrap();
            let _ = gathered.recv().await;
            tell.send(link.local_description().await.unwrap().sdp).unwrap();
            tokio::spawn(async move {
                let mut encoder = OpusEncoder::new(48_000, 1, Application::Voip).unwrap();
                let (mut beat, mut at) = (tokio::time::interval(link::PACKET), 0);
                loop {
                    beat.tick().await;
                    let sound = if talks.load(SeqCst) { tone(600.0, 48_000.0, at, 960) } else { vec![0.0; 960] };
                    at += 960;
                    let mut packet = [0; MAX_PACKET_BYTES];
                    let size = encoder.encode(&sound, 960, &mut packet).unwrap();
                    let _ = voice.write_sample(&Sample { data: packet[..size].to_vec().into(), duration: link::PACKET, ..Default::default() }).await;
                }
            });
            let _ = ended.await;
            link.close().await.unwrap();
        });
    });
    peer.end = Some(end);
    (peer, answer.recv_timeout(LIMIT).unwrap())
}

fn until(events: &Receiver<Event>, wanted: impl Fn(&Event) -> bool) -> Event {
    let end = Instant::now() + LIMIT;
    loop {
        let event = events.recv_timeout(end.saturating_duration_since(Instant::now())).expect("nie przyszło");
        if wanted(&event) {
            return event;
        }
    }
}

fn connect(echo_free: bool) -> (Call, Receiver<Event>, Peer, Arc<Mutex<Vec<i16>>>) {
    let (tell, events) = channel();
    let played = Arc::new(Mutex::new(Vec::new()));
    let own = played.clone();
    let call = Call::with(move || Ok(Box::new(Fake { played: own, echo_free }) as Box<dyn Devices>), move |event| drop(tell.send(event)));
    let Event::Offer(offer) = until(&events, |event| matches!(event, Event::Offer(_) | Event::Failed(_))) else { panic!("bez oferty") };
    assert!(offer.contains("opus/48000/2") && offer.contains("m=application"), "{offer}");
    let (peer, answer) = peer(offer);
    call.answer(answer);
    assert_eq!(until(&events, |event| !matches!(event, Event::Level(_))), Event::Ready);
    (call, events, peer, played)
}

/// Ostatnie pół sekundy.
fn last<T: Copy>(all: &Mutex<Vec<T>>, rate: usize) -> Vec<T> {
    let all = all.lock().unwrap();
    all[all.len().saturating_sub(rate / 2)..].to_vec()
}

fn loud(samples: &[f32]) -> f32 {
    (samples.iter().map(|v| v * v).sum::<f32>() / samples.len().max(1) as f32).sqrt()
}

#[test]
fn sound_goes_both_ways() {
    let (call, events, mut peer, played) = connect(true);
    thread::sleep(Duration::from_millis(700));
    assert!(peer.channel.load(SeqCst), "bez kanału OpenAI nie przyjmie połączenia");
    let heard = last(&peer.heard, 16_000);
    assert!(heard.len() > 4000 && loud(&heard) < 0.001, "wyciszony mikrofon wysyła ciszę: {} {}", heard.len(), loud(&heard));

    call.mic(true);
    assert_eq!(until(&events, |event| matches!(event, Event::Sound { .. })), Event::Sound { speaking: false, hearing: true });
    thread::sleep(Duration::from_millis(800));
    let heard = last(&peer.heard, 16_000);
    assert!(loud(&heard) > 0.05 && (pitch(&heard, 16_000.0) - 400.0).abs() < 15.0, "{} {}", loud(&heard), pitch(&heard, 16_000.0));

    call.mic(false);
    peer.talks.store(true, SeqCst);
    until(&events, |event| matches!(event, Event::Sound { speaking: true, .. }));
    until(&events, |event| matches!(event, Event::Level(level) if *level > 0.5));
    thread::sleep(Duration::from_millis(800));
    let sound: Vec<f32> = last(&played, 48_000).iter().map(|v| f32::from(*v) / 32768.0).collect();
    assert!(loud(&sound) > 0.1 && (pitch(&sound, 48_000.0) - 600.0).abs() < 15.0, "{} {}", loud(&sound), pitch(&sound, 48_000.0));

    call.hush(true);
    until(&events, |event| matches!(event, Event::Sound { speaking: false, .. }));
    thread::sleep(Duration::from_millis(700));
    assert!(last(&played, 48_000).iter().all(|v| *v == 0), "uciszony");
    call.hush(false);
    until(&events, |event| matches!(event, Event::Sound { speaking: true, .. }));

    // Upuszczona rozmowa zwalnia wszystko: wątek ginie, a z nim ostatni nadawca wieści.
    drop(call);
    let end = Instant::now() + LIMIT;
    while events.recv_timeout(Duration::from_millis(500)).is_ok() {
        assert!(Instant::now() < end, "rozmowa trwa dalej");
    }
    peer.end.take();
}

#[test]
fn without_echo_cancelling_the_assistant_does_not_hear_itself() {
    let (call, events, peer, _) = connect(false);
    call.mic(true);
    until(&events, |event| *event == Event::Sound { speaking: false, hearing: true });
    peer.talks.store(true, SeqCst);
    until(&events, |event| matches!(event, Event::Sound { speaking: true, .. }));
    thread::sleep(Duration::from_millis(900));
    assert!(loud(&last(&peer.heard, 16_000)) < 0.001, "mikrofon milczy, gdy asystent mówi");
    peer.talks.store(false, SeqCst);
    until(&events, |event| *event == Event::Sound { speaking: false, hearing: true });
    drop(peer);
}

#[test]
fn trouble_with_devices_is_told_to_the_person() {
    let (tell, events) = channel();
    let _call = Call::with(|| Err("nie ma mikrofonu".into()), move |event| drop(tell.send(event)));
    assert_eq!(events.recv_timeout(LIMIT).unwrap(), Event::Failed("nie ma mikrofonu".into()));
}
