//! Anonymous imports of existing proof observations and Catalog editions.
mod notes;
use mathesis_core::{app::App, model::LEAN4HUMAN_RESULTS_MAX_BYTES};
use std::{sync::Arc, time::Duration};
use tokio::sync::watch;

pub(crate) struct PublicProblems;
async fn site_record(url: &str) -> mathesis_core::CoreResult<serde_json::Value> {
    let bytes = super::materials::fetch_public_index(url, 2 * 1024 * 1024)
        .await
        .map_err(mathesis_core::CoreError::Unavailable)?;
    serde_json::from_slice(&bytes)
        .map_err(|_| mathesis_core::CoreError::Unavailable("invalid problem detail".into()))
}

#[async_trait::async_trait]
impl mathesis_core::app::resolution::ResolutionSource for PublicProblems {
    async fn problem(&self, id: &str) -> mathesis_core::CoreResult<serde_json::Value> {
        site_record(&format!("https://lean4human.org/api/v1/problems/{id}")).await
    }
    async fn staging_edition(
        &self,
        problem: &str,
    ) -> mathesis_core::CoreResult<(serde_json::Value, serde_json::Value)> {
        let url = mathesis_core::app::resolution::staging_problem_url(problem)?;
        let problem = site_record(&url).await?;
        let paper = site_record(&format!("{url}/solution-paper")).await?;
        Ok((problem, paper))
    }
}
pub(crate) async fn run(app: Arc<App>, mut shutdown: watch::Receiver<bool>, url: String) {
    let mut imports = notes::Imports::default();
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
        tokio::select! {
            result=imports.refresh(&app)=>if let Err(error)=result {tracing::warn!(%error,"Catalog note index unavailable");},
            _=shutdown.changed()=>break,
        }
        tokio::select! { _=tokio::time::sleep(Duration::from_secs(300))=>{}, _=shutdown.changed()=>break }
    }
}
