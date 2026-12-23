// Role: run the real program where it cannot start (no display, no such --kernels folder) and see it say so, with
//   its own exit code.

use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
use std::process::Command;

const ANSWER: &str = r#"{"ok":true,"actions":[{"id":"one","name":"First","about":"A","sudo":false}]}"#;

#[test]
fn home_without_a_display_says_so() {
    let dir = std::env::temp_dir().join(format!("atlas-start-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let socket = dir.join("launcher.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    // an invented launcher with one action, so home gets as far as opening its window
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut byte = [0u8; 1];
            while stream.read(&mut byte).unwrap_or(0) == 1 && byte[0] != b'\n' {}
            let _ = stream.write_all(format!("{ANSWER}\n").as_bytes());
        }
    });
    let run = Command::new(env!("CARGO_BIN_EXE_atlas"))
        .args(["--home", "--launcher"])
        .arg(&socket)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&run.stderr);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(run.status.code(), Some(6), "{said}");
    assert!(said.contains("atlas: no display to open a window on"), "{said}");
    assert!(!said.contains("panicked"), "{said}");
}

#[test]
fn a_kernels_folder_that_is_not_there_is_refused() {
    let run = Command::new(env!("CARGO_BIN_EXE_atlas")).args(["--kernels", "/invented/no-such-folder"]).output().unwrap();
    let said = String::from_utf8_lossy(&run.stderr);
    assert_eq!(run.status.code(), Some(2), "{said}");
    assert!(said.contains("atlas: the --kernels folder /invented/no-such-folder cannot be read"), "{said}");
}
