pub mod protocol;

pub use protocol::{
    get_socket_path, send_client_command, toggle_target_lines, IpcCommand, OverlayTarget,
    TOGGLE_TARGETS,
};

pub mod cli;

/// How long a one-shot client keeps retrying while the bar restarts.
/// `systemctl restart` stops the old process and starts the new one, and a
/// self-restart (`--restart-bar`) has the same gap, so a single attempt loses
/// the race with the old listener before the new one binds.
pub const CONNECT_RETRY_BUDGET: std::time::Duration = std::time::Duration::from_secs(2);

const RETRY_STEP: std::time::Duration = std::time::Duration::from_millis(50);

/// `true` when the failure means the bar is being replaced rather than broken.
///
/// - `ConnectionRefused` / `NotFound`: the old listener is gone and the new
///   one has not bound yet.
/// - `ConnectionReset` / `BrokenPipe`: the old listener accepted, then its
///   process went away mid-request.
///
/// A read timeout is deliberately not in this set: a bar that is up but hung
/// should surface as an error instead of silently retrying.
fn bar_is_restarting(e: &std::io::Error) -> bool {
    use std::io::ErrorKind::{BrokenPipe, ConnectionRefused, ConnectionReset, NotFound};
    matches!(
        e.kind(),
        ConnectionRefused | NotFound | ConnectionReset | BrokenPipe
    )
}

fn attempt(path: &std::path::Path, encoded: &[u8]) -> std::io::Result<String> {
    use std::io::{Read, Write};
    let mut stream = std::os::unix::net::UnixStream::connect(path)?;
    // Read timeout so a hung bar cannot block the CLI indefinitely.
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    stream.write_all(encoded)?;
    stream.shutdown(std::net::Shutdown::Write)?;
    let mut resp = String::new();
    stream.read_to_string(&mut resp)?;
    Ok(resp)
}

fn send_retrying(
    path: &std::path::Path,
    encoded: &[u8],
    budget: std::time::Duration,
    step: std::time::Duration,
) -> std::io::Result<String> {
    let deadline = std::time::Instant::now() + budget;
    loop {
        match attempt(path, encoded) {
            Ok(resp) => return Ok(resp),
            Err(e) => {
                if !bar_is_restarting(&e) || std::time::Instant::now() >= deadline {
                    return Err(e);
                }
                std::thread::sleep(step);
            }
        }
    }
}

pub fn send_ipc_sync(cmd: &IpcCommand) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
    let path = std::env::var("XDG_RUNTIME_DIR")
        .map(|d| std::path::PathBuf::from(d).join("moonbeauty.sock"))
        .map_err(|e| format!("XDG_RUNTIME_DIR: {e}"))?;
    let encoded = serde_json::to_vec(cmd)?;
    Ok(send_retrying(
        &path,
        &encoded,
        CONNECT_RETRY_BUDGET,
        RETRY_STEP,
    )?)
}

#[cfg(test)]
mod tests {
    use super::send_retrying;
    use std::time::{Duration, Instant};

    fn temp_socket(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("mb-{name}-{}.sock", std::process::id()))
    }

    #[test]
    fn retry_gives_up_when_nothing_ever_listens() {
        let path = temp_socket("nobody");
        let _ = std::fs::remove_file(&path);
        let started = Instant::now();
        let err = send_retrying(
            &path,
            b"{}",
            Duration::from_millis(150),
            Duration::from_millis(20),
        )
        .expect_err("a missing listener must fail");
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
        assert!(started.elapsed() >= Duration::from_millis(150));
    }

    #[test]
    fn retry_waits_out_a_restart_gap() {
        let path = temp_socket("restart");
        let _ = std::fs::remove_file(&path);
        let server_path = path.clone();
        // Bind only after the client has already started trying.
        let server = std::thread::spawn(move || {
            use std::io::Read;
            std::thread::sleep(Duration::from_millis(120));
            let listener = std::os::unix::net::UnixListener::bind(&server_path).expect("bind");
            let (mut stream, _) = listener.accept().expect("accept");
            let mut buf = Vec::new();
            stream.read_to_end(&mut buf).expect("read");
            assert_eq!(buf, b"{}");
        });
        let resp = send_retrying(
            &path,
            b"{}",
            Duration::from_secs(2),
            Duration::from_millis(20),
        )
        .expect("client should survive the gap");
        assert_eq!(resp, "");
        server.join().expect("server thread");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn only_restart_errors_are_retried() {
        use std::io::{Error, ErrorKind};
        for kind in [
            ErrorKind::ConnectionRefused,
            ErrorKind::NotFound,
            ErrorKind::ConnectionReset,
            ErrorKind::BrokenPipe,
        ] {
            assert!(super::bar_is_restarting(&Error::from(kind)), "{kind:?}");
        }
        // A bar that is up but hung, or a real permission problem, must be
        // reported instead of retried.
        for kind in [
            ErrorKind::TimedOut,
            ErrorKind::WouldBlock,
            ErrorKind::PermissionDenied,
        ] {
            assert!(!super::bar_is_restarting(&Error::from(kind)), "{kind:?}");
        }
    }
}
