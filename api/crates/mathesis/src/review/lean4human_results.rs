//! Existing bounded anonymous refresh pattern, no destination mutations or model lane.
use mathesis_core::{app::App, model::LEAN4HUMAN_RESULTS_MAX_BYTES};
use std::{sync::Arc, time::Duration};
use tokio::sync::watch;
pub(crate) async fn run(app: Arc<App>, mut shutdown: watch::Receiver<bool>, url: String) {
    loop {
        if *shutdown.borrow() {
            break;
        }
        tokio::select! {
            result=async {
                let bytes=super::materials::fetch_public_index(&url,LEAN4HUMAN_RESULTS_MAX_BYTES).await?;
                app.reconcile_lean4human_results(&url,&bytes).await.map_err(|e|e.to_string())
            }=>if let Err(error)=result {tracing::warn!(%error,"external receiver progress retains its prior observations");},
            _=shutdown.changed()=>break,
        }
        tokio::select! { _=tokio::time::sleep(Duration::from_secs(300))=>{}, _=shutdown.changed()=>break }
    }
}
