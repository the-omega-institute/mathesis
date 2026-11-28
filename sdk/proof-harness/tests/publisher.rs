#[test]
fn publication_requires_actual_matching_evidence_and_never_replaces_a_different_record() {
    let status = std::process::Command::new("python3")
        .args(["-B", "tests/test_publish_receipt.py"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status()
        .expect("receipt publisher requires Python 3");
    assert!(status.success());
}
