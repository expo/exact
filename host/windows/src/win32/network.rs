//! Opening a playlist is interruptible at each WinRT operation. Only the media
//! worker polls it. A completion can wake that worker but cannot install a player.
use super::*;
use exact_linux_api::videos::{best, Room, LIMIT};
use std::{
    future::{Future, IntoFuture},
    pin::Pin,
    sync::Weak,
    task::{Context, Poll, Wake, Waker},
};
use windows::{
    core::Interface,
    Foundation::Uri,
    Media::Streaming::Adaptive::AdaptiveMediaSource,
    Networking::Connectivity::{NetworkCostType, NetworkInformation},
    Storage::Streams::{Buffer, DataReader, InputStreamOptions},
    Web::Http::{HttpClient, HttpCompletionOption},
};

struct Signal(Weak<mpsc::SyncSender<()>>);

impl Wake for Signal {
    fn wake(self: Arc<Self>) {
        if let Some(tx) = self.0.upgrade() {
            let _ = tx.try_send(());
        }
    }
}

pub(super) struct Opening {
    owner: Weak<()>,
    future: Pin<Box<dyn Future<Output = Result<MediaSource>>>>,
}

impl Opening {
    pub fn retired(&self) -> bool {
        self.owner.strong_count() == 0
    }

    pub fn poll(
        pending: &mut Option<Self>,
        owner: impl FnOnce() -> Weak<()>,
        signal: &Weak<mpsc::SyncSender<()>>,
        url: &str,
        room: Option<Room>,
    ) -> Result<Option<MediaSource>> {
        let work = pending.get_or_insert_with(|| Self {
            owner: owner(),
            future: Box::pin(open(url.to_owned(), room)),
        });
        let waker = Waker::from(Arc::new(Signal(signal.clone())));
        match work.future.as_mut().poll(&mut Context::from_waker(&waker)) {
            Poll::Pending => Ok(None),
            Poll::Ready(result) => {
                *pending = None;
                result.map(Some)
            }
        }
    }
}

struct Cancel(Option<windows_future::IAsyncInfo>);

impl Drop for Cancel {
    fn drop(&mut self) {
        if let Some(op) = &self.0 {
            let _ = op.Cancel();
        }
    }
}

async fn request<T>(operation: impl Interface + IntoFuture<Output = Result<T>>) -> Result<T> {
    let mut cancel = Cancel(Some(operation.cast()?));
    let result = operation.await;
    cancel.0 = None;
    result
}

fn unrestricted() -> Result<bool> {
    let cost = NetworkInformation::GetInternetConnectionProfile()?.GetConnectionCost()?;
    Ok(cost.NetworkCostType()? == NetworkCostType::Unrestricted
        && !cost.Roaming()?
        && !cost.OverDataLimit()?
        && !cost.ApproachingDataLimit()?)
}

async fn open(url: String, room: Option<Room>) -> Result<MediaSource> {
    let uri = Uri::CreateUri(&HSTRING::from(&url))?;
    if !exact_linux_api::videos::stream(&url) {
        return MediaSource::CreateFromUri(&uri);
    }
    let adaptive = if let Some(room) = room.filter(|_| unrestricted().unwrap_or(false)) {
        preferred(&uri, room).await?
    } else {
        request(AdaptiveMediaSource::CreateFromUriAsync(&uri)?)
            .await?
            .MediaSource()?
    };
    MediaSource::CreateFromAdaptiveMediaSource(&adaptive)
}

/// Give Windows the original bytes and the final URL so relative entries,
/// encryption keys and later changes of quality keep their normal meaning.
async fn preferred(uri: &Uri, room: Room) -> Result<AdaptiveMediaSource> {
    let client = HttpClient::new()?;
    let response =
        request(client.GetWithOptionAsync(uri, HttpCompletionOption::ResponseHeadersRead)?).await?;
    response.EnsureSuccessStatusCode()?;
    let base = response.RequestMessage()?.RequestUri()?;
    let stream = request(response.Content()?.ReadAsInputStreamAsync()?).await?;
    let cap = LIMIT as u32 + 1;
    let buffer =
        request(stream.ReadAsync(&Buffer::Create(cap)?, cap, InputStreamOptions::None)?).await?;
    if buffer.Length()? == cap {
        return request(AdaptiveMediaSource::CreateFromUriAsync(&base)?)
            .await?
            .MediaSource();
    }
    let mut bytes = vec![0; buffer.Length()? as usize];
    DataReader::FromBuffer(&buffer)?.ReadBytes(&mut bytes)?;
    let rate = best(&String::from_utf8_lossy(&bytes), room);
    let memory = unsafe { SHCreateMemStream(Some(&bytes)) }.ok_or_else(Error::empty)?;
    let stream: IRandomAccessStream =
        unsafe { CreateRandomAccessStreamOverStream(&memory, BSOS_DEFAULT)? };
    let content = HSTRING::from("application/vnd.apple.mpegurl");
    let source = request(AdaptiveMediaSource::CreateFromStreamAsync(
        &stream.GetInputStreamAt(0)?,
        &base,
        &content,
    )?)
    .await?
    .MediaSource()?;
    if let Some(rate) = rate {
        if source.AvailableBitrates()?.into_iter().any(|b| b == rate) {
            source.SetInitialBitrate(rate)?;
        }
    }
    Ok(source)
}

#[cfg(test)]
#[path = "../../tests/player/network.rs"]
mod tests;
