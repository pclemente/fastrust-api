// Real Cargo builds, real localhost requests, and a signal sent to the watcher.
// The signal assertion is Unix-specific; the watcher itself is portable.
#![cfg(unix)]

use nix::{
    sys::signal::{Signal, kill},
    unistd::Pid,
};
use std::{
    fs,
    io::{self, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

fn source(path: &Path, version: &str) -> io::Result<()> {
    fs::write(
        path,
        format!(
            r#"use std::{{io::{{Read, Write}}, net::TcpListener}};
pub fn serve() {{
    let addr = std::env::args().nth(1).unwrap();
    let socket = TcpListener::bind(addr).unwrap();
    for stream in socket.incoming() {{
        if let Ok(mut stream) = stream {{
            let mut request = [0; 512];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{version}");
        }}
    }}
}}"#,
            version.len()
        ),
    )
}

fn read_response(addr: SocketAddr) -> Option<String> {
    let mut conn = TcpStream::connect_timeout(&addr, Duration::from_millis(300)).ok()?;
    conn.set_read_timeout(Some(Duration::from_secs(1))).ok()?;
    conn.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .ok()?;
    let mut buf = String::new();
    conn.read_to_string(&mut buf).ok()?;
    Some(buf.split_once("\r\n\r\n")?.1.to_owned())
}

fn wait_for(log: &Path, what: &str, mut matched: impl FnMut() -> bool) {
    let start = Instant::now();
    while !matched() {
        assert!(
            start.elapsed() < Duration::from_secs(45),
            "timeout: {what}\n{}",
            fs::read_to_string(log).unwrap_or_default()
        );
        thread::sleep(Duration::from_millis(80));
    }
}

struct Watcher(Child);
impl Drop for Watcher {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = kill(Pid::from_raw(self.0.id() as i32), Signal::SIGTERM);
            let _ = self.0.wait();
        }
    }
}

#[test]
fn hot_reload_keeps_serving_on_build_error_and_stops_on_interrupt() -> io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("project");
    let alias = tmp.path().join("project-alias");
    fs::create_dir_all(root.join("src/target"))?;
    std::os::unix::fs::symlink(&root, &alias)?;
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='watch-fixture'\nversion='0.0.0'\nedition='2024'\n[workspace]\n",
    )?;
    fs::write(
        root.join("src/main.rs"),
        "mod target; fn main() { target::serve(); }",
    )?;
    let module = root.join("src/target/mod.rs");
    let log = root.join("watch.log");
    let addr = TcpListener::bind(("127.0.0.1", 0))?.local_addr()?;
    source(&module, "one")?;
    let mut watcher = Watcher(
        Command::new(env!("CARGO_BIN_EXE_fastrust"))
            .current_dir(&root)
            .env("CARGO_TARGET_DIR", alias.join("custom-build-dir"))
            .args(["dev", "--", &addr.to_string()])
            .stderr(Stdio::from(fs::File::create(&log)?))
            .spawn()?,
    );
    wait_for(&log, "first build serves", || {
        read_response(addr).as_deref() == Some("one")
    });
    // Let the watcher scan its newly generated lockfile before introducing a real edit.
    assert!(root.join("Cargo.lock").is_file());
    thread::sleep(Duration::from_secs(1));
    fs::write(&module, "this will not compile;")?;
    wait_for(&log, "failed rebuild detected", || {
        fs::read_to_string(&log).is_ok_and(|log| log.contains("build failed;"))
    });
    assert_eq!(read_response(addr).as_deref(), Some("one"));
    source(&module, "second")?;
    wait_for(&log, "rebuilt server serves", || {
        read_response(addr).as_deref() == Some("second")
    });
    kill(Pid::from_raw(watcher.0.id() as i32), Signal::SIGINT)?;
    wait_for(&log, "watcher shuts down", || {
        watcher.0.try_wait().is_ok_and(|s| s.is_some())
    });
    assert!(watcher.0.wait()?.success());
    let output = fs::read_to_string(&log)?;
    assert_eq!(output.matches("fastrust: running ").count(), 2, "{output}");
    assert!(TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_err());
    Ok(())
}

#[test]
fn an_edit_during_the_first_build_triggers_a_second_build() -> io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    fs::create_dir(root.join("src"))?;
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='during-build'\nversion='0.0.0'\nedition='2024'\n[workspace]\n",
    )?;
    fs::write(root.join("value.html"), "first")?;
    // Freeze the build script after it reads the old value, while Cargo owns
    // the build and has already generated the new workspace's lockfile.
    fs::write(
        root.join("build.rs"),
        r#"
use std::io::Write;

fn main() {
    println!("cargo::rerun-if-changed=value.html");
    let value = std::fs::read_to_string("value.html").unwrap();
    println!("cargo::rustc-env=VALUE={value}");
    let mut inputs = std::fs::OpenOptions::new()
        .create(true).append(true).open("inputs.log").unwrap();
    writeln!(inputs, "{value}").unwrap();
    while !std::path::Path::new("resume").exists() {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}"#,
    )?;
    fs::write(
        root.join("src/main.rs"),
        r#"fn main() { println!("{}", env!("VALUE")); }"#,
    )?;
    let log = root.join("watch.log");
    let started = root.join("started.log");
    let inputs = root.join("inputs.log");
    let _watcher = Watcher(
        Command::new(env!("CARGO_BIN_EXE_fastrust"))
            .current_dir(root)
            .env("CARGO_TARGET_DIR", root.join("target"))
            .arg("dev")
            .stdout(Stdio::from(fs::File::create(&started)?))
            .stderr(Stdio::from(fs::File::create(&log)?))
            .spawn()?,
    );
    wait_for(&log, "first build script reads its input", || {
        fs::read_to_string(&inputs).is_ok_and(|lines| lines == "first\n")
    });
    fs::write(root.join("value.html"), "edited")?;
    fs::write(root.join("resume"), "")?;
    // A slow first process may be replaced before it prints anything.
    // Check both compiler inputs and what the replacement actually ran.
    wait_for(&log, "replacement runs the edited build", || {
        fs::read_to_string(&started).is_ok_and(|lines| lines.lines().last() == Some("edited"))
    });
    assert_eq!(fs::read_to_string(inputs)?, "first\nedited\n");
    Ok(())
}
