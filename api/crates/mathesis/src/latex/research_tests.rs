use super::*;
use mathesis_core::{
    app::{App, Upload},
    memory::MemoryStores,
    model::*,
    policy::Policy,
    ports::SystemClock,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[tokio::test]
async fn typed_media_revisions_and_research_exports_preserve_bytes_and_privacy() {
    let stores = Arc::new(MemoryStores::default());
    let app = App::new(
        stores.ports(Arc::new(SystemClock), Arc::new(LatexReader)),
        Policy::default(),
        BTreeSet::new(),
    );
    let identity = VerifiedIdentity {
        subject: "author".into(),
        name: Some("Author".into()),
        email: None,
        picture: None,
    };
    app.sign_in(&identity).await.unwrap();
    let caller = app.caller(&identity).await.unwrap();
    let new: NewPaper = serde_json::from_value(serde_json::json!({
        "kind":"conjecture", "processing_consent":AI_PROCESSING_CONSENT_VERSION,
        "authors":[{"name":"Author"}], "ai_disclosure":{"level":"none","statement":"None."},
        "typed_conjecture":{"title":"A & B", "statement":"For every $n$, $n=n$. % preserved", "background":"Check the diagonal.","origin":"An experiment"}
    })).unwrap();
    let typed = new.typed_conjecture.clone().unwrap();
    let media = b"\x89PNG\r\n\x1a\n\x00\x00diagram bytes".to_vec();
    let files = BTreeMap::from([
        ("conjecture.tex".into(), vec![]),
        ("evidence/diagram.png".into(), media.clone()),
        ("mathesis-evidence.json".into(), serde_json::to_vec(&serde_json::json!({"schema_version":1,"files":[{"path":"evidence/diagram.png","kind":"supplement","description":"A diagonal example","claims":["C1"]}]})).unwrap()),
    ]);
    let s = app
        .submit_paper(
            &caller,
            new.clone(),
            Upload {
                filename: "supplements.zip".into(),
                bytes: mathesis_latex::archive::pack(&files).unwrap(),
            },
        )
        .await
        .unwrap();
    assert_eq!(s.title, "A & B");
    assert_eq!(s.extracted[0].statement, typed.statement);
    assert_eq!(s.versions[0].typed_conjecture, Some(typed.clone()));
    let attachment = app
        .paper_evidence_file(&caller, &s.id, Some(1), "evidence/diagram.png")
        .await
        .unwrap();
    assert_eq!(attachment.bytes, media);
    let preview = app
        .paper_evidence_preview(&caller, &s.id, Some(1), "evidence/diagram.png")
        .await
        .unwrap();
    assert_eq!(preview.content_type, "image/png");
    let mut changed = typed.clone();
    changed.statement = "For every $n$, $n+0=n$.".into();
    let revised = app
        .upload_conjecture_version(
            &caller,
            &s.id,
            Upload {
                filename: String::new(),
                bytes: vec![],
            },
            "Clarify the claim".into(),
            Some(AI_PROCESSING_CONSENT_VERSION.into()),
            changed.clone(),
        )
        .await
        .unwrap();
    assert_eq!(revised.status, SubmissionStatus::Draft);
    assert_eq!(revised.versions.len(), 2);
    assert_eq!(revised.extracted[0].statement, changed.statement);
    assert_eq!(revised.versions[0], s.versions[0]);
    assert_eq!(revised.versions[0].evidence, revised.versions[1].evidence);
    assert_ne!(
        revised.versions[0].archive.sha256,
        revised.versions[1].archive.sha256
    );
    let exported = app.research_archive(&caller, &s.id, true).await.unwrap();
    let private_files = unpack(&exported.bytes, &exported.filename, Limits::default()).unwrap();
    assert!(private_files.contains_key("private/review.md"));
    assert!(private_files.contains_key("private/review.json"));
    assert!(
        private_files
            .keys()
            .any(|p| p.starts_with("private/source/v1/"))
    );
    assert!(
        private_files
            .keys()
            .any(|p| p.starts_with("private/source/v2/"))
    );
    let workspace: serde_json::Value =
        serde_json::from_slice(&private_files["research/workspace.json"]).unwrap();
    assert!(workspace.get("review").is_none());
    assert_eq!(private_files[".gitignore"], b"private/\n");
    let exported = app.research_archive(&caller, &s.id, false).await.unwrap();
    let shared = unpack(&exported.bytes, &exported.filename, Limits::default()).unwrap();
    assert!(!shared.keys().any(|p| p.starts_with("private/")));
    let workspace: serde_json::Value =
        serde_json::from_slice(&shared["research/workspace.json"]).unwrap();
    assert!(workspace.get("review").is_none());
    // A client archive cannot supply a replacement mathematical source.
    let mut malicious = files.clone();
    malicious.insert("conjecture.tex".into(), b"replacement".to_vec());
    assert!(
        app.submit_paper(
            &caller,
            new,
            Upload {
                filename: "supplements.zip".into(),
                bytes: mathesis_latex::archive::pack(&malicious).unwrap()
            }
        )
        .await
        .is_err()
    );
}
