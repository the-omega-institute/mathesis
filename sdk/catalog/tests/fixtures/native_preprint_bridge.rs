// Executed inside Catalog 66666323's preprint_source::tests against the current
// Core/SDK path dependencies. This is a source/byte bridge test, never a proof.
#[test]
fn current_core_workspace_release_and_sdk_snapshot_pass_the_pinned_native_consumer() {
    use mathesis_core::{
        app::App,
        memory::MemoryStores,
        model::*,
        policy::Policy,
        ports::{PaperReader, SystemClock},
    };
    use std::{
        io::{Read, Write},
        sync::Arc,
    };
    struct Reader;
    impl PaperReader for Reader {
        fn read(
            &self,
            _: &[u8],
            _: &str,
        ) -> std::result::Result<mathesis_core::ports::ReadPaper, String> {
            Err("not manuscript intake".into())
        }
        fn source_zip(
            &self,
            m: &BTreeMap<String, Vec<u8>>,
        ) -> std::result::Result<Vec<u8>, String> {
            mathesis_latex::source_members::create_zip(m).map_err(|e| e.to_string())
        }
        fn complete_text_members(
            &self,
            b: &[u8],
        ) -> std::result::Result<BTreeMap<String, Vec<u8>>, String> {
            mathesis_latex::source_members::read(b)
                .map(|p| p.members)
                .map_err(|e| e.to_string())
        }
    }
    let fixture: Value = serde_json::from_str(include_str!(
        "../../tests/fixtures/preprint-preparation-input.json"
    ))
    .unwrap();
    let text = fixture["manuscript"].as_str().unwrap().to_owned();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let (release, state, archive, access, media) = runtime.block_on(async {
        let stores = Arc::new(MemoryStores::default());
        let app = App::new(
            stores.ports(Arc::new(SystemClock), Arc::new(Reader)),
            Policy::default(),
            BTreeSet::new(),
        );
        let owner = app
            .sign_in(&VerifiedIdentity {
                subject: "native-bridge-teacher".into(),
                name: Some("Teacher".into()),
                email: None,
                picture: None,
            })
            .await
            .unwrap();
        let caller = Caller::from_person(&owner);
        let project = app
            .new_research_project(
                &caller,
                NewResearchProject {
                    request_key: Some("native-project-0001".into()),
                    seed: fixture["release"]["statement"].as_str().unwrap().into(),
                    title: "An exact finite argument".into(),
                },
            )
            .await
            .unwrap();
        assert_eq!(project.revision, 0);
        let artifact = app
            .contribute_workspace(
                &caller,
                &project.id,
                WorkspaceContribution {
                    request_key: "native-file-0001".into(),
                    text: "Private contextual comment omitted from publication".into(),
                    context: WorkspaceContext::Project,
                    file: Some(WorkspaceFileInput {
                        path: "draft/source.md".into(),
                        base_version: 0,
                        content_base64: STANDARD.encode(text.as_bytes()),
                        rights: ResourceRights::Owned,
                    }),
                    url: None,
                },
            )
            .await
            .unwrap();
        let file = artifact.file.as_ref().unwrap();
        let release = app
            .publish_preprint(
                &caller,
                AuthenticationMethod::CookieSession,
                &project.id,
                NewPreprintRelease {
                    revision: project.revision,
                    request_key: "native-release-0001".into(),
                    authors: vec!["Wenlin Zhang".into(), "Haobo Ma".into()],
                    abstract_text: fixture["release"]["abstract_text"].as_str().unwrap().into(),
                    resource_versions: vec![],
                    workspace_artifacts: vec![PublishWorkspaceVersion {
                        artifact: artifact.id.clone(),
                        title: "Complete original manuscript".into(),
                        kind: "manuscript".into(),
                        file_version: Some(file.version),
                        file_sha256: Some(file.blob.sha256.clone()),
                        rights: file.rights,
                    }],
                    research_rounds: vec![],
                    rights_confirmed: true,
                    license: "CC-BY-4.0".into(),
                },
            )
            .await
            .unwrap();
        let state = app
            .select_preprint_preparation(
                &caller,
                AuthenticationMethod::CookieSession,
                &release.id,
                SelectPreprintPreparation {
                    request_key: "native-select-0001".into(),
                    release_sha256: release.digest.clone(),
                    marker: PREPRINT_PREPARATION_MARKER.into(),
                    context: serde_json::from_value(fixture["input"]["context"].clone()).unwrap(),
                    self_contained: true,
                    rights_confirmed: true,
                    license: release.license.clone(),
                },
            )
            .await
            .unwrap();
        let archive = app.preprint_preparation_source(&release.id).await.unwrap();
        let access = app.preprint_repository_access(&release.id).await.unwrap();
        let media = app
            .preprint_media(&release.id, &artifact.id, file.version)
            .await
            .unwrap()
            .1;
        assert!(stores.queued().await.is_empty());
        (release, state, archive, access, media)
    });
    let release_json = serde_json::to_value(&release).unwrap();
    let input: PreparationInput =
        serde_json::from_value(serde_json::to_value(&state.input).unwrap()).unwrap();
    let native_work = work(&release_json, &input).unwrap();
    assert_eq!(
        package(&native_work, &archive).unwrap().members["source.md"],
        text.as_bytes()
    );
    assert!(
        !serde_json::to_string(&native_work)
            .unwrap()
            .contains("Private contextual comment")
    );
    let base_path = format!("/api/v1/preprints/{}", release.id);
    let bytes = |v: Value| serde_json::to_vec(&v).unwrap();
    let routes = BTreeMap::from([
        (
            "/api/v1/preprints".into(),
            bytes(json!({"items":[release_json],"next_before":null})),
        ),
        (
            base_path.clone(),
            bytes(serde_json::to_value(&release).unwrap()),
        ),
        (
            format!("{base_path}/repository"),
            bytes(serde_json::to_value(access).unwrap()),
        ),
        (
            format!("{base_path}/preparation"),
            bytes(serde_json::to_value(state).unwrap()),
        ),
        (format!("{base_path}/preparation/source"), archive.clone()),
        (format!("{base_path}/source.md"), text.as_bytes().to_vec()),
        (
            format!("{base_path}/resources/{}/1/file", release.resources[0].id),
            media,
        ),
    ]);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (stop_tx, stop_rx) = std::sync::mpsc::channel();
    let server = std::thread::spawn(move || {
        while stop_rx.try_recv().is_err() {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream
                        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                        .unwrap();
                    let mut request = Vec::new();
                    let mut buffer = [0u8; 4096];
                    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                        let n = stream.read(&mut buffer).unwrap();
                        if n == 0 {
                            break;
                        }
                        request.extend_from_slice(&buffer[..n]);
                        assert!(request.len() < 16384);
                    }
                    let header = String::from_utf8(request).unwrap();
                    let path = header
                        .split_whitespace()
                        .nth(1)
                        .unwrap()
                        .split('?')
                        .next()
                        .unwrap();
                    let body = routes
                        .get(path)
                        .unwrap_or_else(|| panic!("unexpected current SDK read {path}"));
                    write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len()).unwrap();
                    stream.write_all(body).unwrap();
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(std::time::Duration::from_millis(1))
                }
                Err(e) => panic!("fixture server: {e}"),
            }
        }
    });
    let stage = tempfile::tempdir().unwrap();
    let result = mathesis_catalog::preprints::snapshot(&base, &stage.path().join("preprints"));
    stop_tx.send(()).unwrap();
    server.join().unwrap();
    result.unwrap();
    let discovered = staged(stage.path()).unwrap();
    assert_eq!(discovered.len(), 1);
    assert_eq!(discovered[0]["work"], release.id);
    assert_eq!(discovered[0]["preprint"], native_work["preprint"]);
    assert_eq!(
        discovered[0]["repository_name"],
        format!("paper-{}", release.paper)
    );
    let frozen = stage
        .path()
        .join("preprints")
        .join(format!("paper-{}", release.paper))
        .join("preprints/v1/source.archive");
    assert_eq!(std::fs::read(frozen).unwrap(), archive);
}
