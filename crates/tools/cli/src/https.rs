//! The network for the storage gadget's boot files in the `atlas` binary (atlas-gadget-linux's usbboot fetches through
//! it). The app passes its own fetcher.

use std::time::Duration;

use async_trait::async_trait;
use atlas_gadget_linux::usbboot::MAX_BYTES;
use atlas_release::{Body, Fetch, Reply};

/// The network for the boot files: ureq over rustls (ring, Mozilla's roots built in), run off the async runtime.
/// Lighter in the `atlas` binary than the app's reqwest fetcher, and the files are small enough to read whole.
#[derive(Clone, Copy, Debug, Default)]
pub struct Https;

#[async_trait]
impl Fetch for Https {
    async fn get(&self, url: &str, _offset: u64) -> Result<Reply, String> {
        let url = url.to_string();
        tokio::task::spawn_blocking(move || {
            let config = ureq::Agent::config_builder()
                .http_status_as_error(false)
                .timeout_connect(Some(Duration::from_secs(15)))
                .timeout_global(Some(Duration::from_secs(300)))
                .user_agent(concat!("atlas/", env!("CARGO_PKG_VERSION")))
                .build();
            let mut response = ureq::Agent::new_with_config(config)
                .get(&url)
                .call()
                .map_err(|error| error.to_string())?;
            let status = response.status().as_u16();
            let bytes = response
                .body_mut()
                .with_config()
                .limit(MAX_BYTES + 1)
                .read_to_vec()
                .map_err(|error| error.to_string())?;
            Ok(Reply {
                status,
                body: Box::new(Whole(Some(bytes))),
            })
        })
        .await
        .map_err(|error| error.to_string())?
    }
}

/// A body already read whole.
struct Whole(Option<Vec<u8>>);

#[async_trait]
impl Body for Whole {
    async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.take())
    }
}
