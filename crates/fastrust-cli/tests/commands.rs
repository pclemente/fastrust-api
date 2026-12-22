use std::{
    fs, io,
    path::Path,
    process::{Command, Output},
};

fn cli(dir: &Path, args: &[&str]) -> io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_fastrust"))
        .current_dir(dir)
        .env_remove("CARGO_TARGET_DIR")
        .args(args)
        .output()
}

fn write_bin(path: &Path, name: &str, label: &str) -> io::Result<()> {
    let source = path.join("src/bin");
    fs::create_dir_all(&source)?;
    fs::write(
        source.join(format!("{name}.rs")),
        format!(
            r#"fn main() {{
        println!("{{}} {{}} {{:?}}", "{label}", cfg!(debug_assertions), std::env::args().skip(1).collect::<Vec<_>>());
        std::process::exit(37);
    }}"#
        ),
    )
}

#[test]
fn version_works_outside_a_workspace() -> io::Result<()> {
    let empty = tempfile::tempdir()?;
    for option in ["--version", "-V"] {
        let result = cli(empty.path(), &[option])?;
        assert!(result.status.success());
        assert!(result.stderr.is_empty());
        assert_eq!(
            result.stdout,
            concat!("fastrust ", env!("CARGO_PKG_VERSION"), "\n").as_bytes()
        );
    }
    Ok(())
}

#[test]
fn workspace_selection_arguments_release_and_exit_status() -> io::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let a = root.join("catalog");
    let b = root.join("billing");
    write_bin(&a, "api", "catalog")?;
    write_bin(&a, "admin", "admin")?;
    write_bin(&b, "api", "billing")?;
    fs::write(
        a.join("Cargo.toml"),
        "[package]\nname='catalog'\nversion='0.0.0'\nedition='2024'\ndefault-run='api'\n",
    )?;
    fs::write(
        b.join("Cargo.toml"),
        "[package]\nname='billing'\nversion='0.0.0'\nedition='2024'\n",
    )?;
    let manifest = root.join("Cargo.toml");
    let workspace = "[workspace]\nresolver='3'\nmembers=['catalog','billing']\n";
    fs::write(&manifest, workspace)?;

    for args in [&["dev"][..], &["run", "--bin", "api"]] {
        let output = cli(root, args)?;
        assert!(!output.status.success());
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            error.contains("--package catalog --bin api")
                && error.contains("--package billing --bin api"),
            "{error}"
        );
    }

    for (dir, args, want) in [
        (
            a.join("src"),
            vec!["run", "--", "two words", "--bin", ""],
            "catalog false [\"two words\", \"--bin\", \"\"]",
        ),
        (
            root.to_owned(),
            vec!["run", "-p", "billing"],
            "billing false []",
        ),
        (
            root.to_owned(),
            vec!["run", "--package", "catalog", "--bin", "admin"],
            "admin false []",
        ),
        (
            root.to_owned(),
            vec!["run", "--bin", "admin"],
            "admin false []",
        ),
    ] {
        let out = cli(&dir, &args)?;
        assert_eq!(
            out.status.code(),
            Some(37),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), want);
    }
    fs::write(
        manifest,
        format!("{workspace}default-members=['billing']\n"),
    )?;
    let out = cli(root, &["run"])?;
    assert_eq!(out.status.code(), Some(37));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "billing false []"
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn run_preserves_signals_and_leaves_no_server_behind() -> io::Result<()> {
    use nix::{
        sys::signal::{Signal, kill, killpg},
        unistd::Pid,
    };
    use std::{
        os::unix::process::{CommandExt, ExitStatusExt},
        process::{Child, Stdio},
        thread,
        time::{Duration, Instant},
    };

    struct Group(Child);
    impl Drop for Group {
        fn drop(&mut self) {
            let _ = killpg(Pid::from_raw(self.0.id() as i32), Signal::SIGKILL);
            let _ = self.0.wait();
        }
    }
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    fs::create_dir(dir.join("src"))?;
    fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname='waiter'\nversion='0.0.0'\nedition='2024'\n[workspace]\n",
    )?;
    fs::write(
        dir.join("src/main.rs"),
        r#"fn main() {
        std::fs::write("running.pid",std::process::id().to_string()).unwrap();
        loop { std::thread::park(); }
    }"#,
    )?;
    let mut proc = Group(
        Command::new(env!("CARGO_BIN_EXE_fastrust"))
            .args(["run"])
            .current_dir(dir)
            .env_remove("CARGO_TARGET_DIR")
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .process_group(0)
            .spawn()?,
    );
    let start = Instant::now();
    let pid = loop {
        if let Ok(text) = fs::read_to_string(dir.join("running.pid"))
            && let Ok(pid) = text.parse::<i32>()
        {
            break pid;
        }
        assert!(
            proc.0.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(40),
            "release server did not start"
        );
        thread::sleep(Duration::from_millis(30));
    };
    assert_eq!(
        pid,
        proc.0.id() as i32,
        "release server did not replace the launcher"
    );
    kill(Pid::from_raw(pid), Signal::SIGTERM)?;
    assert_eq!(proc.0.wait()?.signal(), Some(Signal::SIGTERM as i32));
    assert!(kill(Pid::from_raw(pid), None).is_err());
    Ok(())
}
