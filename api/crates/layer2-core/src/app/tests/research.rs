use super::*;

fn resource(id: &str) -> ResearchResourceInput {
    ResearchResourceInput {
        id: id.into(),
        kind: ResearchResourceKind::Literature,
        title: "Related work".into(),
        body: "Read the hypotheses before applying the result.".into(),
        url: Some("https://arxiv.org/abs/2601.00001".into()),
        expected_revision: 0,
    }
}

#[tokio::test]
async fn research_roles_preserve_private_reviews_ownership_history_and_revocation() {
    let w = World::new().await;
    let author = w.person("author", &[]).await;
    let contributor = w.person("contributor", &[]).await;
    let viewer = w.person("viewer", &[]).await;
    let editor = w.person("research-editor", &[]).await;
    let stranger = w.person("stranger", &[]).await;
    let staff = w.person("staff", &[Role::Reviewer]).await;
    let s = w.submit(&author, "t", false).await;
    assert!(matches!(
        w.app.research_workspace(&stranger, &s.id).await,
        Err(CoreError::NotFound { .. })
    ));
    let settings = ResearchSettings {
        repository: Some("https://github.com/example/research".into()),
        members: vec![
            ResearchMember {
                person: contributor.person.clone(),
                role: ResearchRole::Contributor,
            },
            ResearchMember {
                person: viewer.person.clone(),
                role: ResearchRole::Viewer,
            },
            ResearchMember {
                person: editor.person.clone(),
                role: ResearchRole::Editor,
            },
        ],
    };
    let view = w
        .app
        .set_research_settings(&author, &s.id, s.revision, settings.clone())
        .await
        .unwrap();
    assert!(view.can_manage && view.review.is_some());
    let invited = w.app.research_workspace(&editor, &s.id).await.unwrap();
    assert!(invited.can_edit_all && !invited.can_manage && invited.review.is_none());
    assert_eq!(invited.statements, s.extracted);
    assert!(!invited.statements_confirmed);
    assert!(invited.workspace.settings.members.is_empty());
    assert!(
        !serde_json::to_value(&invited)
            .unwrap()
            .as_object()
            .unwrap()
            .contains_key("review")
    );
    for caller in [&contributor, &viewer, &editor] {
        assert!(w.app.submission(caller, &s.id).await.is_err());
        assert!(w.app.review_report(caller, &s.id).await.is_err());
        assert!(w.app.research_archive(caller, &s.id, true).await.is_err());
        assert!(
            w.app
                .set_research_settings(caller, &s.id, view.revision, settings.clone())
                .await
                .is_err()
        );
    }
    assert!(
        w.app
            .save_research_resource(&viewer, &s.id, resource("viewer-item"))
            .await
            .is_err()
    );
    assert!(
        w.app
            .save_research_resource(&staff, &s.id, resource("staff-item"))
            .await
            .is_err()
    );
    let created = w
        .app
        .save_research_resource(&contributor, &s.id, resource("reading"))
        .await
        .unwrap();
    let retry = w
        .app
        .save_research_resource(&contributor, &s.id, resource("reading"))
        .await
        .unwrap();
    assert_eq!(created.revision, retry.revision);
    assert_eq!(retry.workspace.resources.len(), 1);
    let mut edit = resource("reading");
    edit.expected_revision = 1;
    edit.body = "An updated comparison.".into();
    let revised = w
        .app
        .save_research_resource(&editor, &s.id, edit)
        .await
        .unwrap();
    assert_eq!(revised.workspace.resources.len(), 2);
    assert_eq!(revised.workspace.resources[1].creator, contributor.person);
    assert_eq!(revised.workspace.resources[1].updated_by, editor.person);
    assert!(matches!(
        w.app
            .save_research_resource(&contributor, &s.id, resource("reading"))
            .await,
        Err(CoreError::Conflict(_))
    ));
    w.app
        .save_research_resource(&author, &s.id, resource("author-item"))
        .await
        .unwrap();
    let mut foreign = resource("author-item");
    foreign.expected_revision = 1;
    assert!(matches!(
        w.app
            .save_research_resource(&contributor, &s.id, foreign)
            .await,
        Err(CoreError::Forbidden(_))
    ));
    let current = w.app.research_workspace(&author, &s.id).await.unwrap();
    assert!(matches!(
        w.app
            .set_research_settings(&author, &s.id, s.revision, ResearchSettings::default())
            .await,
        Err(CoreError::Conflict(_))
    ));
    w.app
        .set_research_settings(
            &author,
            &s.id,
            current.revision,
            ResearchSettings::default(),
        )
        .await
        .unwrap();
    assert!(matches!(
        w.app.research_workspace(&editor, &s.id).await,
        Err(CoreError::NotFound { .. })
    ));
    assert!(
        w.app
            .save_research_resource(&contributor, &s.id, resource("after-revocation"))
            .await
            .is_err()
    );
    let final_view = w.app.research_workspace(&author, &s.id).await.unwrap();
    assert_eq!(final_view.workspace.resources.len(), 3);
}

#[tokio::test]
async fn research_validates_members_repository_and_resource_inputs_without_mutating_the_source() {
    let w = World::new().await;
    let author = w.person("author", &[]).await;
    let s = w.submit(&author, "t", false).await;
    for repository in [
        "https://github.com/a/b?token=bad",
        "https://github.com/a/b/pull/1",
        "http://github.com/a/b",
        "https://github.com/../repo",
        "https://evil.example/a/b",
    ] {
        assert!(
            w.app
                .set_research_settings(
                    &author,
                    &s.id,
                    s.revision,
                    ResearchSettings {
                        repository: Some(repository.into()),
                        members: vec![]
                    }
                )
                .await
                .is_err()
        );
    }
    assert!(
        w.app
            .set_research_settings(
                &author,
                &s.id,
                s.revision,
                ResearchSettings {
                    repository: None,
                    members: vec![ResearchMember {
                        person: "unknown".into(),
                        role: ResearchRole::Editor
                    }]
                }
            )
            .await
            .is_err()
    );
    let mut invalid = resource("../escape");
    assert!(
        w.app
            .save_research_resource(&author, &s.id, invalid.clone())
            .await
            .is_err()
    );
    invalid.id = "valid".into();
    invalid.url = Some("javascript:alert(1)".into());
    assert!(
        w.app
            .save_research_resource(&author, &s.id, invalid)
            .await
            .is_err()
    );
    w.app
        .save_research_resource(&author, &s.id, resource("valid"))
        .await
        .unwrap();
    let updated = w.app.submission(&author, &s.id).await.unwrap();
    assert_eq!(s.versions, updated.versions);
    assert_eq!(s.claims_revision, updated.claims_revision);
    assert_eq!(s.status, updated.status);
    let mut old = serde_json::to_value(&updated).unwrap();
    old.as_object_mut().unwrap().remove("research");
    let restored: Submission = serde_json::from_value(old).unwrap();
    assert!(
        restored.research.resources.is_empty() && restored.research.settings.members.is_empty()
    );
}
