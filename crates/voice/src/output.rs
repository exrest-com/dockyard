//! Odtwarzanie na domyślnych głośnikach przez WASAPI. Własne, bo tylko tak przerywa się
//! w kilka milisekund.

use windows::Win32::{
    Media::Audio::*,
    System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL},
};

const PCM: u16 = 1;

/// Który głośnik jest teraz domyślny.
pub fn default_id() -> Option<String> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let raw = devices.GetDefaultAudioEndpoint(eRender, eConsole).ok()?.GetId().ok()?;
        let id = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0 as *const _));
        id
    }
}

/// Otwarty głośnik. Zwolnienie natychmiast ucisza.
pub struct Output {
    client: IAudioClient,
    render: IAudioRenderClient,
    size: u32,
    pub rate: u32,
}

impl Output {
    /// Wątek musi mieć zainicjowany COM.
    pub fn open(rate: u32) -> windows::core::Result<Self> {
        let format = WAVEFORMATEX {
            wFormatTag: PCM,
            nChannels: 1,
            nSamplesPerSec: rate,
            nAvgBytesPerSec: rate * 2,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let client: IAudioClient = devices.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)?;
            let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            // 100 ms bufora (w jednostkach 100 ns).
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 1_000_000, 0, &format, None)?;
            let render = client.GetService()?;
            let size = client.GetBufferSize()?;
            client.Start()?;
            Ok(Output { client, render, size, rate })
        }
    }

    /// Wstrzymuje w miejscu; to, co czeka w buforze, zostaje.
    pub fn pause(&self, on: bool) -> windows::core::Result<()> {
        unsafe { if on { self.client.Stop() } else { self.client.Start() } }
    }

    /// Ile próbek czeka jeszcze na odtworzenie.
    pub fn waiting(&self) -> windows::core::Result<u32> {
        unsafe { self.client.GetCurrentPadding() }
    }

    /// Dokłada tyle, ile się zmieści, i mówi ile.
    pub fn write(&self, samples: &[i16]) -> windows::core::Result<usize> {
        let count = (self.size - self.waiting()?).min(samples.len() as u32);
        if count > 0 {
            unsafe {
                let buffer = self.render.GetBuffer(count)?;
                let bytes = std::slice::from_raw_parts_mut(buffer, count as usize * 2);
                for (target, sample) in bytes.as_chunks_mut::<2>().0.iter_mut().zip(samples) {
                    *target = sample.to_le_bytes();
                }
                self.render.ReleaseBuffer(count, 0)?;
            }
        }
        Ok(count as usize)
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}
