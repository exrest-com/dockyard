//! Pytania do serwerów kalendarzy. Przez WinRT, bo bierze ustawienia sieci i pośrednika z Windows.

use crate::Trouble;
use std::{
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::Error,
    Storage::Streams::{Buffer, DataReader, InputStreamOptions},
    Web::Http::{
        Filters::{HttpBaseProtocolFilter, HttpCacheReadBehavior, HttpCacheWriteBehavior, HttpCookieUsageBehavior},
        HttpClient, HttpCompletionOption, HttpRequestMessage, HttpResponseMessage,
    },
};
use windows_future::AsyncStatus;

const PIECE: u32 = 256 * 1024;

/// Czeka na operację Windows nie dłużej niż do `until`.
macro_rules! wait {
    ($operation:expr, $until:expr) => {{
        let operation = $operation.map_err(away)?;
        let mut nap = Duration::from_millis(1);
        while operation.Status().map_err(away)? == AsyncStatus::Started {
            if Instant::now() >= $until {
                let _ = operation.Cancel();
                return Err(Trouble::Away);
            }
            thread::sleep(nap);
            nap = (nap * 3 / 2).min(Duration::from_millis(100));
        }
        operation.GetResults().map_err(away)?
    }};
}

pub fn away(_: Error) -> Trouble {
    Trouble::Away
}

fn client() -> windows::core::Result<HttpClient> {
    let filter = HttpBaseProtocolFilter::new()?;
    filter.SetAllowAutoRedirect(false)?;
    filter.SetAllowUI(false)?;
    filter.SetCookieUsageBehavior(HttpCookieUsageBehavior::NoCookies)?;
    let cache = filter.CacheControl()?;
    cache.SetReadBehavior(HttpCacheReadBehavior::NoCache)?;
    cache.SetWriteBehavior(HttpCacheWriteBehavior::NoCache)?; // wydarzenia nie zostają na dysku
    HttpClient::Create(&filter)
}

/// Początek odpowiedzi. Treść dopiero przychodzi, więc klient musi zostać do końca czytania.
pub struct Reply {
    pub response: HttpResponseMessage,
    _client: HttpClient,
}

/// Wysyła pytanie i czeka na sam początek odpowiedzi.
pub fn send(request: &HttpRequestMessage, until: Instant) -> Result<Reply, Trouble> {
    let client = client().map_err(|_| Trouble::Unclear)?;
    let response = wait!(client.SendRequestWithOptionAsync(request, HttpCompletionOption::ResponseHeadersRead), until);
    Ok(Reply { response, _client: client })
}

impl Reply {
    pub fn status(&self) -> Result<i32, Trouble> {
        Ok(self.response.StatusCode().map_err(away)?.0)
    }

    /// Treść odpowiedzi, najwyżej `largest` bajtów.
    pub fn read(&self, largest: usize, until: Instant) -> Result<Vec<u8>, Trouble> {
        let stream = wait!(self.response.Content().map_err(away)?.ReadAsInputStreamAsync(), until);
        let buffer = Buffer::Create(PIECE).map_err(away)?;
        let mut file = Vec::new();
        loop {
            let piece = wait!(stream.ReadAsync(&buffer, PIECE, InputStreamOptions::None), until);
            let length = piece.Length().map_err(away)? as usize;
            if length == 0 {
                return Ok(file);
            }
            if file.len() + length > largest {
                return Err(Trouble::TooBig);
            }
            let from = file.len();
            file.resize(from + length, 0);
            DataReader::FromBuffer(&piece).and_then(|reader| reader.ReadBytes(&mut file[from..])).map_err(away)?;
        }
    }
}
