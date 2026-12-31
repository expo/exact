//! Opening an address is interruptible at each WinRT operation: dropping the future cancels
//! the operation that it waits for.
use super::{opening::gather, *};
use exact_linux_api::videos::{best, Room, LIMIT};
use std::future::IntoFuture;
use windows::{
    core::Interface,
    Foundation::Uri,
    Media::Streaming::Adaptive::AdaptiveMediaSource,
    Networking::Connectivity::{NetworkCostType, NetworkInformation},
    Storage::Streams::{Buffer, DataReader, InputStreamOptions},
    Web::Http::{HttpClient, HttpCompletionOption},
};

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

pub(super) async fn open(url: String, room: Option<Room>) -> Result<MediaSource> {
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
    let read = |most: usize| {
        let (stream, most) = (&stream, most as u32);
        async move {
            let buffer = Buffer::Create(most)?;
            let buffer =
                request(stream.ReadAsync(&buffer, most, InputStreamOptions::None)?).await?;
            let mut part = vec![0; buffer.Length()? as usize];
            DataReader::FromBuffer(&buffer)?.ReadBytes(&mut part)?;
            Ok::<_, Error>(part)
        }
    };
    let bytes = gather(LIMIT + 1, read).await?;
    if bytes.len() > LIMIT {
        return request(AdaptiveMediaSource::CreateFromUriAsync(&base)?)
            .await?
            .MediaSource();
    }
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
