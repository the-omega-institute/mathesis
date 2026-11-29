//! Real native CLI transport fixtures, not publication/verification evidence.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    process::Command,
};
fn sha(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn fixture() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    fs::create_dir(t.path().join("manuscript")).unwrap();
    fs::write(
        t.path().join("manuscript/note.tex"),
        b"Exact scientific source\n",
    )
    .unwrap();
    fs::write(t.path().join("paper.pdf"), b"%PDF-test\n").unwrap();
    fs::write(t.path().join("mathesis.json"),serde_json::to_vec(&json!({"schema":"mathesis.pre-reviewed-delivery.v1","producer":"fixture","work_id":"test-note","version":1,"previous_version":null,"authorize_publication":true,"paper":{"title":"Synthetic transport fixture","abstract":"A checked package transport test.","authors":[{"name":"Fixture Author"}],"license":"CC-BY-4.0"},"review":{"verdict":"PASS","record":{"fixture":"No mathematical review claimed"}}})).unwrap()).unwrap();
    t
}
#[test]
fn native_dry_run_is_offline_and_emits_no_credential() {
    let t = fixture();
    let out = Command::new(env!("CARGO_BIN_EXE_mathesis-ops"))
        .args(["deliver", t.path().to_str().unwrap(), "--dry-run"])
        .env("MATHESIS_URL", "invalid-must-not-be-read")
        .env("MATHESIS_TOKEN", "SECRET-SENTINEL")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let value: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(!String::from_utf8_lossy(&out.stdout).contains("SECRET-SENTINEL"));
    assert_eq!(value["review"]["pdf_sha256"], sha(b"%PDF-test\n"));
    assert!(value["paper"].get("kind").is_none());
}
#[test]
fn multipart_post_carries_exact_pdf_source_and_metadata() {
    let t = fixture();
    let expected = mathesis_catalog::operations::collection::package(
        t.path(),
        "mathesis.json",
        "paper.pdf",
        "manuscript",
        &Default::default(),
    )
    .unwrap();
    let (body, kind) =
        mathesis_catalog::operations::collection::multipart(&expected.0, &expected.1, &expected.2)
            .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(10)))
            .unwrap();
        let mut request = vec![];
        let split = loop {
            let mut buffer = [0; 4096];
            let n = stream.read(&mut buffer).unwrap();
            assert!(n > 0);
            request.extend_from_slice(&buffer[..n]);
            if let Some(i) = request.windows(4).position(|b| b == b"\r\n\r\n") {
                break i + 4;
            }
        };
        let headers = String::from_utf8_lossy(&request[..split]).to_lowercase();
        assert!(headers.starts_with("post /api/v1/pre-reviewed-deliveries "));
        assert!(headers.contains("authorization: bearer test-token"));
        assert!(headers.contains(&format!("content-type: {}", kind.to_lowercase())));
        let length = headers
            .lines()
            .find_map(|s| s.strip_prefix("content-length: "))
            .unwrap()
            .parse::<usize>()
            .unwrap();
        while request.len() - split < length {
            let mut buffer = [0; 4096];
            let n = stream.read(&mut buffer).unwrap();
            assert!(n > 0);
            request.extend_from_slice(&buffer[..n]);
        }
        assert_eq!(&request[split..], body.as_slice());
        let response = b"{\"status\":\"collected\"}";
        write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",response.len()).unwrap();
        stream.write_all(response).unwrap();
    });
    let out = Command::new(env!("CARGO_BIN_EXE_mathesis-ops"))
        .args(["deliver", t.path().to_str().unwrap()])
        .env("MATHESIS_URL", format!("http://{address}"))
        .env("MATHESIS_TOKEN", "test-token")
        .output()
        .unwrap();
    server.join().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stdout).unwrap()["status"],
        "collected"
    );
}
#[test]
fn redirects_never_forward_credentials_or_repeat_post() {
    let t = fixture();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.write_all(b"HTTP/1.1 307 Temporary Redirect\r\nLocation: http://127.0.0.1:1/private\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
    });
    let out = Command::new(env!("CARGO_BIN_EXE_mathesis-ops"))
        .args(["deliver", t.path().to_str().unwrap()])
        .env("MATHESIS_URL", format!("http://{address}"))
        .env("MATHESIS_TOKEN", "SECRET-SENTINEL")
        .output()
        .unwrap();
    server.join().unwrap();
    assert!(!out.status.success());
    assert!(!String::from_utf8_lossy(&out.stderr).contains("SECRET-SENTINEL"));
    assert!(!String::from_utf8_lossy(&out.stderr).contains("127.0.0.1:1"));
}
