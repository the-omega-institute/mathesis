//! Anonymous bounded reads; durable replacement and live visibility belong to Core.
use std::{sync::Arc, time::Duration};

use mathesis_core::{app::App, model::PREPARED_TARGETS_MAX_BYTES};
use tokio::sync::watch;

pub(crate) async fn run(app: Arc<App>, mut shutdown: watch::Receiver<bool>, url: String) {
    loop {
        if *shutdown.borrow() {
            break;
        }
        tokio::select! {
            result = async {
                let bytes = super::materials::fetch_public_index(&url, PREPARED_TARGETS_MAX_BYTES).await?;
                app.reconcile_prepared_targets_index(&bytes).await.map_err(|e| e.to_string())
            } => if let Err(error) = result {
                tracing::warn!(%error, "prepared targets retain their previous durable snapshot");
            },
            _ = shutdown.changed() => break,
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(300)) => {},
            _ = shutdown.changed() => break,
        }
    }
}
