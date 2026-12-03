//! One cheap sequential cache worker; no model or compilation requests.
use std::{sync::Arc, time::Duration};

use mathesis_core::app::App;
use tokio::sync::watch;

pub(crate) async fn run(app: Arc<App>, mut shutdown: watch::Receiver<bool>) {
    loop {
        if *shutdown.borrow() {
            break;
        }
        match app.source_reading_candidates().await {
            Ok(candidates) => {
                for (work, version) in candidates {
                    if *shutdown.borrow() {
                        return;
                    }
                    // Await the bounded local extractor so dropping this loop cannot
                    // leave concurrent attempts or replace an admitted provider task.
                    if let Err(error) = app.prepare_public_source_reading(&work, version).await {
                        tracing::warn!(%work, version, %error, "public PDF source reading remains unavailable; later cache pass will retry");
                    }
                }
            }
            Err(error) => tracing::warn!(%error, "public source reading discovery will retry"),
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(300)) => {},
            _ = shutdown.changed() => break,
        }
    }
}
