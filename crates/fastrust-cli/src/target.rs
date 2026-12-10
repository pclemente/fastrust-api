//! Resolve Cargo's workspace context before deciding which binary to launch.
use std::{
    env,
    ffi::{OsStr, OsString},
    io,
    path::{Path, PathBuf},
};

use serde_json::Value;

pub struct Workspace {
    pub root: PathBuf,
    pub target: PathBuf,
    metadata: Value,
}

impl Workspace {
    pub fn read() -> io::Result<Self> {
        let result = super::cargo()
            .args(["metadata", "--no-deps", "--format-version", "1"])
            .output()?;
        if !result.status.success() {
            return Err(io::Error::other(
                String::from_utf8_lossy(&result.stderr).trim().to_string(),
            ));
        }
        let metadata: Value = serde_json::from_slice(&result.stdout)?;
        let path = |key: &str| {
            metadata[key]
                .as_str()
                .map(PathBuf::from)
                .ok_or_else(|| io::Error::other("unexpected Cargo metadata"))
        };
        Ok(Self {
            root: path("workspace_root")?,
            target: path("target_directory")?,
            metadata,
        })
    }

    pub fn select(
        &self,
        package: Option<&OsStr>,
        binary: Option<&OsStr>,
    ) -> io::Result<(OsString, OsString)> {
        // Cargo itself validates fully qualified selections, including package-ID specs.
        if let (Some(pkg), Some(bin)) = (package, binary) {
            return Ok((pkg.into(), bin.into()));
        }
        let packages = self.metadata["packages"]
            .as_array()
            .ok_or_else(|| io::Error::other("missing Cargo packages"))?;
        let defaults = self.metadata["workspace_default_members"]
            .as_array()
            .ok_or_else(|| io::Error::other("missing workspace default members"))?;
        let cwd = env::current_dir()?.canonicalize()?;
        // Inside a member prefer that crate. At a workspace root honor Cargo's
        // default-members, which may differ from the complete list of packages.
        let current = packages
            .iter()
            .filter_map(|p| {
                let dir = Path::new(p["manifest_path"].as_str()?).parent()?;
                (dir != self.root && cwd.starts_with(dir))
                    .then_some((dir.components().count(), &p["id"]))
            })
            .max_by_key(|(depth, _)| *depth)
            .map(|(_, id)| id);
        let mut choices = Vec::new();
        for p in packages {
            let Some(name) = p["name"].as_str() else {
                continue;
            };
            let applicable = match (package, current) {
                (Some(wanted), _) => wanted == OsStr::new(name),
                (None, Some(id)) => id == &p["id"],
                (None, None) => defaults.contains(&p["id"]),
            };
            if !applicable {
                continue;
            }
            let default_run = p["default_run"].as_str();
            for t in p["targets"].as_array().into_iter().flatten() {
                if !t["kind"]
                    .as_array()
                    .is_some_and(|k| k.iter().any(|v| v == "bin"))
                {
                    continue;
                }
                let Some(bin) = t["name"].as_str() else {
                    continue;
                };
                if let Some(wanted) = binary {
                    if wanted != OsStr::new(bin) {
                        continue;
                    }
                } else if default_run.is_some_and(|chosen| chosen != bin) {
                    continue;
                }
                choices.push((name, bin));
            }
        }
        choices.sort_unstable();
        match choices.as_slice() {
            [(p, b)] => Ok((p.into(), b.into())),
            [] => Err(io::Error::other(
                "no matching Cargo binary; select one with --package <PACKAGE> --bin <BINARY>",
            )),
            many => {
                let candidates = many
                    .iter()
                    .map(|(p, b)| format!("  --package {p} --bin {b}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                Err(io::Error::other(format!(
                    "multiple Cargo binaries match; choose one:\n{candidates}"
                )))
            }
        }
    }
}
