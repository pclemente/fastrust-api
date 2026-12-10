//! Local development only. Build a replacement before stopping the current server.
use std::{
    collections::BTreeMap,
    env,
    ffi::{OsStr, OsString},
    fs,
    io::{self, BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command, ExitCode, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, SystemTime},
};

use serde_json::Value;

const POLL: Duration = Duration::from_millis(200);
const HELP: &str = "Usage: fastrust dev --package <PACKAGE> --bin <BINARY> [-- <SERVER_ARGS>...]\n\n\
Build and run a Cargo binary. On source changes, replace it after a successful build.\n\
Watches workspace Rust, TOML, SQL, common web assets, and Cargo.lock. Press Ctrl+C to stop.";

struct Options {
    package: OsString,
    binary: OsString,
    args: Vec<OsString>,
}

fn parse() -> Result<Option<Options>, &'static str> {
    let mut args = env::args_os().skip(1);
    match args.next().as_deref().and_then(OsStr::to_str) {
        Some("--help" | "-h") | None => return Ok(None),
        Some("dev") => {}
        _ => return Err("expected the 'dev' command"),
    }
    let mut package = None;
    let mut binary = None;
    let mut server_args = Vec::new();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--help" | "-h") => return Ok(None),
            Some("--package" | "-p") if package.is_none() => {
                package = Some(args.next().ok_or("missing package name")?)
            }
            Some("--bin") if binary.is_none() => {
                binary = Some(args.next().ok_or("missing binary name")?)
            }
            Some("--") => {
                server_args.extend(args);
                break;
            }
            _ => return Err("unknown or duplicate option"),
        }
    }
    Ok(Some(Options {
        package: package.ok_or("--package is required")?,
        binary: binary.ok_or("--bin is required")?,
        args: server_args,
    }))
}

fn main() -> ExitCode {
    match parse() {
        Ok(Some(options)) => match dev(options) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("fastrust: {err}");
                ExitCode::FAILURE
            }
        },
        Ok(None) => {
            println!("{HELP}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("fastrust: {err}\n\n{HELP}");
            ExitCode::from(2)
        }
    }
}

fn cargo() -> Command {
    Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

fn workspace() -> io::Result<(PathBuf, PathBuf)> {
    let output = cargo()
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
    }
    let data: Value = serde_json::from_slice(&output.stdout)?;
    let path = |key: &str| {
        data[key]
            .as_str()
            .map(PathBuf::from)
            .ok_or_else(|| io::Error::other("unexpected cargo metadata"))
    };
    Ok((path("workspace_root")?, path("target_directory")?))
}

type Snapshot = BTreeMap<PathBuf, (SystemTime, u64)>;

fn snapshot(root: &Path, target: &Path) -> io::Result<Snapshot> {
    let mut files = BTreeMap::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        for item in fs::read_dir(dir)? {
            let item = item?;
            let kind = item.file_type()?;
            let path = item.path();
            if kind.is_dir() {
                if path != target
                    && !matches!(
                        item.file_name().to_str(),
                        Some("target" | ".git" | ".idea" | ".vscode" | "node_modules")
                    )
                {
                    dirs.push(path);
                }
            } else if kind.is_file()
                && (item.file_name() == "Cargo.lock"
                    || matches!(
                        path.extension().and_then(OsStr::to_str),
                        Some(
                            "rs" | "sql"
                                | "toml"
                                | "html"
                                | "css"
                                | "js"
                                | "json"
                                | "yaml"
                                | "yml"
                                | "graphql"
                        )
                    ))
            {
                let meta = item.metadata()?;
                files.insert(path, (meta.modified()?, meta.len()));
            }
        }
    }
    Ok(files)
}

// Own a process group on Unix so cancelling a build also stops Cargo's rustc/linker.
struct Managed(Child);

impl Managed {
    fn spawn(command: &mut Command) -> io::Result<Self> {
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        command.spawn().map(Self)
    }
}

impl Drop for Managed {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use nix::{
                sys::signal::{Signal, killpg},
                unistd::Pid,
            };
            let group = Pid::from_raw(self.0.id() as i32);
            if killpg(group, Signal::SIGTERM).is_ok() {
                let start = std::time::Instant::now();
                loop {
                    let _ = self.0.try_wait(); // reap a finished leader before testing its group
                    if killpg(group, None).is_err() {
                        break;
                    }
                    if start.elapsed() >= Duration::from_secs(2) {
                        let _ = killpg(group, Signal::SIGKILL);
                        break;
                    }
                    thread::sleep(Duration::from_millis(20));
                }
            }
        }
        #[cfg(not(unix))]
        {
            let _ = self.0.kill();
        }
        let _ = self.0.wait();
    }
}

fn build(options: &Options, stop: &AtomicBool) -> io::Result<Option<PathBuf>> {
    let mut child = Managed::spawn(
        cargo()
            .args([
                "build",
                "--message-format=json-render-diagnostics",
                "--package",
            ])
            .arg(&options.package)
            .arg("--bin")
            .arg(&options.binary)
            .stdout(Stdio::piped()),
    )?;
    let stdout = child
        .0
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("missing Cargo output"))?;
    let binary = options.binary.clone();
    // Drain the pipe while Cargo runs; diagnostics go directly to stderr.
    let read = thread::spawn(move || -> io::Result<Option<PathBuf>> {
        let mut artifact = None;
        for line in BufReader::new(stdout).lines() {
            let line = line?;
            if let Ok(event) = serde_json::from_str::<Value>(&line)
                && event["reason"] == "compiler-artifact"
                && event["target"]["name"].as_str().map(OsStr::new) == Some(binary.as_os_str())
                && event["target"]["kind"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|v| v == "bin"))
                && let Some(path) = event["executable"].as_str()
            {
                artifact = Some(PathBuf::from(path));
            }
        }
        Ok(artifact)
    });

    let status = loop {
        if stop.load(Ordering::Relaxed) {
            drop(child);
            let _ = read.join();
            return Ok(None);
        }
        if let Some(status) = child.0.try_wait()? {
            break status;
        }
        thread::sleep(Duration::from_millis(40));
    };
    let artifact = read
        .join()
        .map_err(|_| io::Error::other("failed reading Cargo output"))??;
    if !status.success() {
        eprintln!("fastrust: build failed; keeping the last good server, if any");
        return Ok(None);
    }
    artifact
        .map(Some)
        .ok_or_else(|| io::Error::other("Cargo did not report a binary artifact"))
}

struct Server {
    process: Managed,
    // Windows locks the executable while it is running. Run a private copy
    // so Cargo can still replace its target without interrupting this server.
    // Fields drop in order: stop the child before deleting its temporary copy.
    #[cfg(windows)]
    _copy: tempfile::TempDir,
}

impl Server {
    fn start(executable: &Path, args: &[OsString]) -> io::Result<Self> {
        #[cfg(windows)]
        let (executable, copy) = {
            let copy = tempfile::Builder::new()
                .prefix("fastrust-dev-")
                .tempdir_in(
                    executable
                        .parent()
                        .ok_or_else(|| io::Error::other("missing binary directory"))?,
                )?;
            let binary = copy.path().join("server.exe");
            fs::copy(executable, &binary)?;
            (binary, copy)
        };
        let process = Managed::spawn(Command::new(executable).args(args))?;
        Ok(Self {
            process,
            #[cfg(windows)]
            _copy: copy,
        })
    }
}

fn dev(options: Options) -> io::Result<()> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    ctrlc::set_handler(move || flag.store(true, Ordering::Relaxed)).map_err(io::Error::other)?;
    let (root, target) = workspace()?;
    let mut seen = snapshot(&root, &target)?;
    let mut server: Option<Server> = None;
    let mut dirty = true;
    eprintln!("fastrust: watching {}", root.display());
    while !stop.load(Ordering::Relaxed) {
        if dirty {
            if let Some(executable) = build(&options, &stop)?
                && !stop.load(Ordering::Relaxed)
            {
                drop(server.take());
                server = Some(Server::start(&executable, &options.args)?);
                eprintln!("fastrust: running {}", executable.display());
            }
            dirty = false;
        }
        if let Some(process) = &mut server
            && let Some(status) = process.process.0.try_wait()?
        {
            eprintln!("fastrust: server exited ({status}); waiting for a change");
            server.take();
        }
        thread::sleep(POLL);
        match snapshot(&root, &target) {
            Ok(next) if next != seen => {
                seen = next;
                dirty = true;
            }
            // Editors can rename a file between read_dir and metadata. Try
            // again on the next tick without throwing away the running server.
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(err),
            _ => {}
        }
    }
    Ok(())
}
