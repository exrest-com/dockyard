//! Połączenie z OpenAI. Oferta idzie do niego przez Codexa, a potem dźwięk płynie wprost między nami a nimi.

use crate::talk::Order;
use std::{
    sync::{mpsc::Sender, Arc},
    time::Duration,
};
use tokio::sync::mpsc::UnboundedReceiver;
use webrtc::{
    api::{interceptor_registry::register_default_interceptors, media_engine::{MediaEngine, MIME_TYPE_OPUS}, setting_engine::SettingEngine, APIBuilder},
    ice::mdns::MulticastDnsMode,
    interceptor::registry::Registry,
    media::Sample,
    peer_connection::{configuration::RTCConfiguration, peer_connection_state::RTCPeerConnectionState, sdp::session_description::RTCSessionDescription, RTCPeerConnection},
    rtp_transceiver::rtp_codec::{RTCRtpCodecCapability, RTCRtpCodecParameters, RTPCodecType},
    track::track_local::track_local_static_sample::TrackLocalStaticSample,
};

/// Długość jednej paczki dźwięku.
pub const PACKET: Duration = Duration::from_millis(20);
/// Krótsze zaniki sieci połączenie naprawia samo.
const LOST: Duration = Duration::from_secs(5);
const FAILED: Duration = Duration::from_secs(10);
const ALIVE: Duration = Duration::from_secs(2);

pub enum Out {
    Answer(String),
    Sound(Vec<u8>),
}

fn opus() -> RTCRtpCodecCapability {
    RTCRtpCodecCapability { mime_type: MIME_TYPE_OPUS.into(), clock_rate: 48_000, channels: 2, sdp_fmtp_line: "minptime=10;useinbandfec=1".into(), rtcp_feedback: vec![] }
}

pub async fn connection() -> webrtc::error::Result<RTCPeerConnection> {
    let mut media = MediaEngine::default();
    media.register_codec(RTCRtpCodecParameters { capability: opus(), payload_type: 111, ..Default::default() }, RTPCodecType::Audio)?;
    let registry = register_default_interceptors(Registry::new(), &mut media)?;
    let mut settings = SettingEngine::default();
    settings.set_ice_multicast_dns_mode(MulticastDnsMode::Disabled); // OpenAI ma publiczny adres, nie ma kogo szukać w domu
    settings.set_ice_timeouts(Some(LOST), Some(FAILED), Some(ALIVE));
    APIBuilder::new().with_media_engine(media).with_interceptor_registry(registry).with_setting_engine(settings).build().new_peer_connection(RTCConfiguration::default()).await
}

/// Prowadzi jedno połączenie, dopóki ktoś trzyma drugi koniec `out`.
pub async fn run(tell: Sender<Order>, mut out: UnboundedReceiver<Out>) {
    if let Err(e) = keep(&tell, &mut out).await {
        let _ = tell.send(Order::Broken(Some(e.to_string())));
    }
}

async fn keep(tell: &Sender<Order>, out: &mut UnboundedReceiver<Out>) -> webrtc::error::Result<()> {
    let link = connection().await?;
    let told = tell.clone();
    link.on_track(Box::new(move |track, _, _| {
        let told = told.clone();
        Box::pin(async move {
            tokio::spawn(async move {
                while let Ok((packet, _)) = track.read_rtp().await {
                    if told.send(Order::Heard(packet.header.sequence_number, packet.payload.to_vec())).is_err() {
                        break;
                    }
                }
            });
        })
    }));
    let told = tell.clone();
    link.on_peer_connection_state_change(Box::new(move |state| {
        let _ = match state {
            RTCPeerConnectionState::Connected => told.send(Order::Connected(true)),
            RTCPeerConnectionState::Disconnected => told.send(Order::Connected(false)),
            RTCPeerConnectionState::Failed => told.send(Order::Broken(None)),
            _ => Ok(()),
        };
        Box::pin(async {})
    }));
    let voice = Arc::new(TrackLocalStaticSample::new(opus(), "voice".into(), "dockyard".into()));
    let sender = link.add_track(voice.clone()).await?;
    // Raporty odbioru trzeba czytać, inaczej nikt ich nie obsłuży.
    tokio::spawn(async move { while sender.read_rtcp().await.is_ok() {} });
    let _events = link.create_data_channel("oai-events", None).await?; // bez niego OpenAI nie przyjmie połączenia
    let offer = link.create_offer(None).await?;
    let sdp = offer.sdp.clone();
    link.set_local_description(offer).await?;
    // Nie czekamy na własne adresy: OpenAI ma publiczny i to my nawiązujemy z nim połączenie.
    let _ = tell.send(Order::Offer(sdp));
    while let Some(out) = out.recv().await {
        match out {
            Out::Answer(sdp) => link.set_remote_description(RTCSessionDescription::answer(sdp)?).await?,
            Out::Sound(data) => drop(voice.write_sample(&Sample { data: data.into(), duration: PACKET, ..Default::default() }).await),
        }
    }
    link.close().await
}
