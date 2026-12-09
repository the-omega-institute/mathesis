use super::*;
use crate::ports::ExplorationStore;
use base64::{Engine, engine::general_purpose::STANDARD};
fn create(key: &str) -> NewResearchProject {
    NewResearchProject {
        request_key: Some(key.into()),
        seed: "Does this argument require compactness?".into(),
        title: String::new(),
    }
}
fn contribution(key: &str) -> WorkspaceContribution {
    WorkspaceContribution {
        request_key: key.into(),
        text: "Check compactness at this step.".into(),
        context: WorkspaceContext::Question { version: 1 },
        file: None,
        url: None,
    }
}
fn file(key: &str, base: u32, bytes: &[u8]) -> WorkspaceContribution {
    WorkspaceContribution {
        file: Some(WorkspaceFileInput {
            path: "notes/argument.txt".into(),
            base_version: base,
            content_base64: STANDARD.encode(bytes),
            rights: ResourceRights::Owned,
        }),
        ..contribution(key)
    }
}
#[tokio::test]
async fn workspace_create_and_append_retries_conflicts_acl_and_concurrent_additions() {
    let w = World::new().await;
    let owner = w.person("workspace-owner", &[]).await;
    let other = w.person("workspace-outsider", &[]).await;
    let (a, b) = tokio::join!(
        w.app
            .new_research_project(&owner, create("create-key-0001")),
        w.app
            .new_research_project(&owner, create("create-key-0001"))
    );
    let p = a.unwrap();
    assert_eq!(p.id, b.unwrap().id);
    assert!(!p.processing_allowed);
    assert!(w.stores.take_job().await.is_none());
    let mut changed = create("create-key-0001");
    changed.seed = "Different question".into();
    assert!(matches!(
        w.app.new_research_project(&owner, changed).await,
        Err(CoreError::Conflict(_))
    ));
    assert_ne!(
        p.id,
        w.app
            .new_research_project(&other, create("create-key-0001"))
            .await
            .unwrap()
            .id
    );
    assert!(matches!(
        w.app.workspace_history(&other, &p.id, None, None).await,
        Err(CoreError::NotFound { .. })
    ));
    let a = w
        .app
        .contribute_workspace(&owner, &p.id, contribution("append-key-0001"))
        .await
        .unwrap();
    assert_eq!(
        a.id,
        w.app
            .contribute_workspace(&owner, &p.id, contribution("append-key-0001"))
            .await
            .unwrap()
            .id
    );
    let mut bad = contribution("append-key-0001");
    bad.text = "changed".into();
    assert!(matches!(
        w.app.contribute_workspace(&owner, &p.id, bad).await,
        Err(CoreError::Conflict(_))
    ));
    let (a, b) = tokio::join!(
        w.app
            .contribute_workspace(&owner, &p.id, contribution("append-key-0002")),
        w.app
            .contribute_workspace(&owner, &p.id, contribution("append-key-0003"))
    );
    assert_ne!(a.unwrap().id, b.unwrap().id);
    assert_eq!(
        w.app
            .workspace_history(&owner, &p.id, None, None)
            .await
            .unwrap()
            .items
            .len(),
        3
    );
    let p = w
        .app
        .set_project_member(
            &owner,
            &p.id,
            p.revision,
            other.person.clone(),
            Some(ProjectRole::Viewer),
        )
        .await
        .unwrap();
    assert!(matches!(
        w.app
            .contribute_workspace(&other, &p.id, contribution("viewer-append-0001"))
            .await,
        Err(CoreError::Forbidden(_))
    ));
    let p = w
        .app
        .set_project_member(
            &owner,
            &p.id,
            p.revision,
            other.person.clone(),
            Some(ProjectRole::Contributor),
        )
        .await
        .unwrap();
    let a = w
        .app
        .contribute_workspace(&other, &p.id, contribution("teacher-append-0001"))
        .await
        .unwrap();
    assert_eq!(a.actor, other.person);
    assert!(w.stores.take_job().await.is_none());
}
#[tokio::test]
async fn workspace_file_versions_exact_snapshots_and_owner_only_waiting_admission() {
    let w = World::new().await;
    let owner = w.person("file-owner", &[]).await;
    let editor = w.person("file-editor", &[]).await;
    let p = w
        .app
        .new_research_project(&owner, create("file-project-0001"))
        .await
        .unwrap();
    let p = w
        .app
        .set_project_member(
            &owner,
            &p.id,
            p.revision,
            editor.person.clone(),
            Some(ProjectRole::Editor),
        )
        .await
        .unwrap();
    let first = w
        .app
        .contribute_workspace(
            &owner,
            &p.id,
            file("file-version-0001", 0, b"exact bytes\0\xff"),
        )
        .await
        .unwrap();
    let (a, b) = tokio::join!(
        w.app
            .contribute_workspace(&owner, &p.id, file("file-version-0002", 1, b"edit A")),
        w.app
            .contribute_workspace(&editor, &p.id, file("file-version-0003", 1, b"edit B"))
    );
    assert_ne!(a.is_ok(), b.is_ok());
    let latest = a.ok().or_else(|| b.ok()).unwrap();
    assert_eq!(latest.file.as_ref().unwrap().version, 2);
    assert_eq!(
        w.app
            .workspace_file(&editor, &p.id, &first.id)
            .await
            .unwrap()
            .1,
        b"exact bytes\0\xff"
    );
    let input = NewWorkspaceSnapshot {
        request_key: "snapshot-key-0001".into(),
        project_revision: p.revision,
        artifacts: vec![first.id.clone()],
        parent: None,
    };
    let snapshot = w
        .app
        .commit_workspace_snapshot(&owner, &p.id, input.clone())
        .await
        .unwrap();
    assert_eq!(
        snapshot.id,
        w.app
            .commit_workspace_snapshot(&owner, &p.id, input)
            .await
            .unwrap()
            .id
    );
    assert_eq!(snapshot.files[0].blob, first.file.unwrap().blob);
    let run = NewWorkspaceExecution {
        snapshot: snapshot.id.clone(),
        exploration: NewExplorationRun {
            revision: p.revision,
            request_key: "workspace-run-0001".into(),
            rounds: 1,
            minutes: 5,
            processing_request: AI_PROCESSING_REQUEST_VERSION.into(),
        },
    };
    assert!(matches!(
        w.app
            .request_workspace_execution(&editor, &p.id, run.clone())
            .await,
        Err(CoreError::Forbidden(_))
    ));
    let v = w
        .app
        .request_workspace_execution(&owner, &p.id, run.clone())
        .await
        .unwrap();
    assert_eq!(v.status, "queued");
    assert_eq!(
        v.run.id,
        w.app
            .request_workspace_execution(&owner, &p.id, run)
            .await
            .unwrap()
            .run
            .id
    );
    let r = ExplorationStore::run(w.stores.as_ref(), &v.run.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(r.provider_binding.unwrap()["snapshot"], snapshot.id);
    assert!(r.progress.is_null());
}
#[tokio::test]
async fn workspace_history_exceeds_legacy_inline_limit_and_context_is_bounded_without_rewriting_legacy()
 {
    let w = World::new().await;
    let owner = w.person("history-owner", &[]).await;
    let p = w
        .app
        .new_research_project(&owner, create("history-project-0001"))
        .await
        .unwrap();
    // Exercise the actual store CAS with >500 original immutable entries and >2 MiB metadata.
    let mut h = WorkspaceHistory::empty(&p.id);
    for n in 0..510 {
        let previous = h.revision;
        h.revision += 1;
        h.artifacts.push(WorkspaceArtifact {
            provenance: None,
            id: format!("artifact-{n:05}"),
            project: p.id.clone(),
            request_key: format!("history-key-{n:05}"),
            request_digest: "fixture".into(),
            text: "x".repeat(5000),
            context: WorkspaceContext::Question { version: 1 },
            file: None,
            url: None,
            actor: owner.person.clone(),
            agent_owner: None,
            created_at: chrono::Utc::now(),
        });
        ExplorationStore::save_workspace(w.stores.as_ref(), &h, previous)
            .await
            .unwrap();
    }
    let context = w.app.workspace_context(&owner, &p.id).await.unwrap();
    assert_eq!(context.artifacts.len(), 20);
    assert_eq!(context.omitted_artifacts, 490);
    let mut count = 0;
    let mut before = None;
    loop {
        let page = w
            .app
            .workspace_history(&owner, &p.id, Some(100), before)
            .await
            .unwrap();
        count += page.items.len();
        before = page.next_before;
        if before.is_none() {
            break;
        }
    }
    assert_eq!(count, 510);
    assert_eq!(
        w.app
            .workspace_artifact(&owner, &p.id, "artifact-00000")
            .await
            .unwrap()
            .text
            .len(),
        5000
    );
    let current = w.app.research_project(&owner, &p.id).await.unwrap();
    assert_eq!(current.revision, p.revision);
    assert!(current.resources.is_empty());
    assert_eq!(current.seed_history.len(), 1);
    let stale = h.clone();
    h.revision += 1;
    h.artifacts[0].text = "overwrite".into();
    assert!(
        ExplorationStore::save_workspace(w.stores.as_ref(), &h, stale.revision)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn stored_large_files_are_not_silently_admitted_to_bounded_cma_transfer() {
    let w = World::new().await;
    let owner = w.person("large-workspace-owner", &[]).await;
    let p = w
        .app
        .new_research_project(&owner, create("large-workspace-project"))
        .await
        .unwrap();
    let a = w
        .app
        .contribute_workspace(
            &owner,
            &p.id,
            file("large-file-contribution", 0, &vec![7; 30 * 1024 * 1024]),
        )
        .await
        .unwrap();
    let snapshot = w
        .app
        .commit_workspace_snapshot(
            &owner,
            &p.id,
            NewWorkspaceSnapshot {
                request_key: "large-file-snapshot".into(),
                project_revision: p.revision,
                artifacts: vec![a.id],
                parent: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(snapshot.files[0].blob.bytes, 30 * 1024 * 1024);
    let error = w
        .app
        .request_workspace_execution(
            &owner,
            &p.id,
            NewWorkspaceExecution {
                snapshot: snapshot.id,
                exploration: NewExplorationRun {
                    revision: p.revision,
                    request_key: "large-file-execution".into(),
                    rounds: 1,
                    minutes: 5,
                    processing_request: AI_PROCESSING_REQUEST_VERSION.into(),
                },
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(error,CoreError::Invalid(ref message) if message.contains("1 MiB per file")));
    assert!(w.stores.take_job().await.is_none());
    assert!(
        !w.app
            .research_project(&owner, &p.id)
            .await
            .unwrap()
            .processing_allowed
    );
}
