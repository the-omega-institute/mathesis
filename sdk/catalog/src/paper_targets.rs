//! Keep paper repository evidence outside the frozen node and receipt projections.
use super::*;
use mathesis_core::model::PaperProofTarget;

const TARGET_PATH: &str = "paper-targets.json";
const BOARD_PATH: &str = "contribution-leaderboard.json";

pub(crate) fn collect(client: &Client, base: &str, root: &Path) -> Result<()> {
    let Some(bytes) =
        request_optional_bytes(client, &format!("{base}/formalization-requests"), true)?
    else {
        return Ok(());
    };
    let pool: Value = serde_json::from_slice(&bytes)?;
    let Some(targets) = pool.get("paper_targets") else {
        return Ok(());
    };
    let targets: Vec<PaperProofTarget> = serde_json::from_value(targets.clone())?;
    if targets.is_empty() {
        return Ok(());
    }
    let board = get_json(
        client,
        &format!("{base}/formalization-requests/leaderboard?period=all&include_paper_targets=true"),
    )?;
    let identities: BTreeSet<&str> = targets
        .iter()
        .map(|target| target.identity.as_str())
        .collect();
    let rows = board["rows"]
        .as_array()
        .ok_or_else(|| msg("invalid contribution leaderboard"))?;
    for row in rows {
        if let Some(targets) = row.get("paper_targets") {
            let targets = targets
                .as_array()
                .ok_or_else(|| msg("invalid ranked paper targets"))?;
            if targets.iter().any(|target| {
                target["identity"]
                    .as_str()
                    .is_none_or(|id| !identities.contains(id))
            }) {
                return Err(msg(
                    "paper target pool changed while collecting the contribution board",
                ));
            }
        }
    }
    write_json(&root.join("raw").join(TARGET_PATH), &pool["paper_targets"])?;
    write_json(&root.join("raw").join(BOARD_PATH), &board)
}

pub(crate) fn render(snapshot: &Path, output: &Path) -> Result<()> {
    for name in [TARGET_PATH, BOARD_PATH] {
        let file = snapshot.join("raw").join(name);
        if file.try_exists()? {
            fs::create_dir_all(output.join("index"))?;
            fs::copy(file, output.join("index").join(name))?;
        }
    }
    Ok(())
}
