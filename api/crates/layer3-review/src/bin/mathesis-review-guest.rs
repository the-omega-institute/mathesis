//! Runs only inside one credential-free Job. All data lives in the pod's
//! memory volume. Nothing from the manuscript goes to the container log.
use std::{
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::TcpListener,
    process::{Command, Stdio},
    time::Duration,
};

fn require(ok: bool) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::other("invalid review frame"))
    }
}

// One local Codex request per admitted step. Only the JSON body crosses
// the bridge. No remote-selected origin, method, headers or redirects.
fn exchange(listener: TcpListener) -> io::Result<()> {
    let (mut socket, _) = listener.accept()?;
    socket.set_read_timeout(Some(Duration::from_secs(30)))?;
    let mut reader = BufReader::new(socket.try_clone()?.take(9_000_000));
    let mut line = String::new();
    reader.read_line(&mut line)?;
    require(line.trim() == "POST /v1/responses HTTP/1.1")?;
    let mut length = None;
    for _ in 0..100 {
        line.clear();
        require(reader.read_line(&mut line)? > 0 && line.len() <= 16384)?;
        if line == "\r\n" {
            break;
        }
        let (name, value) = line.split_once(':').ok_or(io::ErrorKind::InvalidData)?;
        if name.eq_ignore_ascii_case("content-length") {
            require(length.is_none())?;
            length = value.trim().parse::<usize>().ok();
        }
        require(
            !name.eq_ignore_ascii_case("transfer-encoding")
                && !name.eq_ignore_ascii_case("content-encoding"),
        )?;
    }
    let n = length.ok_or(io::ErrorKind::InvalidData)?;
    require(line == "\r\n" && (1..=8_000_000).contains(&n))?;
    let mut body = vec![0; n];
    reader.read_exact(&mut body)?;
    fs::write("request.part", body)?;
    fs::rename("request.part", "request")?;
    while !std::path::Path::new("response").exists() {
        std::thread::sleep(Duration::from_millis(300))
    }
    let data = fs::read("response")?;
    require(data.len() <= 16_000_000)?;
    write!(
        socket,
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
        data.len()
    )?;
    socket.write_all(&data)
}

fn run() -> io::Result<()> {
    let model = fs::read_to_string("model")?;
    require(
        !model.is_empty()
            && model.len() <= 100
            && model
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)),
    )?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let addr = listener.local_addr()?;
    for name in ["home", "temp", "scratch"] {
        fs::create_dir(name)?
    }
    let mut child = Command::new("./codex")
        .env_clear()
        .env("HOME", "/work/home")
        .env("TMPDIR", "/work/temp")
        .env("PATH", "/bin")
        .env("CODEX_HOME", "/work/home")
        .args([
            "exec",
            "--ignore-user-config",
            "--skip-git-repo-check",
            "--ephemeral",
            "--no-subagents",
            "--no-read-memories",
            "--web-search",
            "disabled",
            "--disable",
            "shell_tool",
            "--disable",
            "unified_exec",
            "--disable",
            "apps",
            "--disable",
            "plugins",
            "--disable",
            "multi_agent_v2",
            "--sandbox",
            "read-only",
            "--color",
            "never",
            "-C",
            "/work/scratch",
            "-m",
            &model,
            "--effort",
            "high",
            "-c",
            "model_provider=\"review\"",
            "-c",
            "model_providers.review.name=\"review\"",
            "-c",
            &format!("model_providers.review.base_url=\"http://{addr}/v1\""),
            "-c",
            "model_providers.review.wire_api=\"responses\"",
            "-c",
            "model_providers.review.stream_idle_timeout_ms=3600000",
            "-c",
            "model_providers.review.stream_max_retries=0",
            "-c",
            "model_providers.review.request_max_retries=0",
            "-o",
            "/work/final.part",
            "-",
        ])
        .stdin(fs::File::open("prompt")?)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let endpoint = std::thread::spawn(move || exchange(listener));
    loop {
        if let Some(status) = child.try_wait()? {
            require(
                status.success()
                    && endpoint.is_finished()
                    && endpoint.join().is_ok_and(|x| x.is_ok()),
            )?;
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    let size = fs::metadata("final.part")?.len();
    require((1..=2_000_000).contains(&size))?;
    fs::rename("final.part", "result")
}
fn main() {
    if run().is_err() {
        std::process::exit(1)
    }
}
