//! The brain this app starts: the Python planner (`freefall.cli serve`) on a
//! free loopback port, with an owner token so it serves only this app.
//!
//! Python is looked up in this order:
//! 1. `FREEFALL_PYTHON` (development: a venv with `pip install -e .`);
//! 2. `brain\python\python.exe` in the app's resource folder (the installer);
//! 3. `brain\python\python.exe` next to the executable;
//! 4. `python` on PATH, which must have the brain installed.

use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use freefall_windows::brain::StartedBrain;

use crate::owner;
use crate::secrets::Secrets;
use crate::settings::{self, Settings};

pub const START_WAIT: Duration = Duration::from_secs(90);

pub struct Brain {
    started: StartedBrain,
    pub url: String,
    pub token: String,
    pub python: PathBuf,
}

impl Brain {
    /// The brain's `note:` lines (a missing key, a fallback it chose).
    pub fn notes(&self) -> Vec<String> {
        self.started.notes()
    }

    pub fn lines(&self) -> Vec<String> {
        self.started.lines()
    }

    /// Why the brain is gone, if it exited.
    pub fn exited(&mut self) -> Option<String> {
        self.started.exited()
    }
}

/// Where Python is, and whether it is the bundled, isolated one.
pub fn find_python(resource_dir: Option<&Path>) -> (PathBuf, bool) {
    if let Some(p) = std::env::var_os("FREEFALL_PYTHON").filter(|p| !p.is_empty()) {
        return (PathBuf::from(p), false);
    }
    let exe_dir = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
    for dir in [resource_dir.map(Path::to_path_buf), exe_dir].into_iter().flatten() {
        let python = dir.join("brain").join("python").join("python.exe");
        if python.is_file() {
            return (python, true);
        }
    }
    (PathBuf::from(if cfg!(windows) { "python" } else { "python3" }), false)
}

fn free_port() -> Result<SocketAddr, String> {
    let l = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("no free local port: {e}"))?;
    l.local_addr().map_err(|e| e.to_string())
}

/// Write the brain's config and start it. Keys go into its environment only.
pub fn start(s: &Settings, secrets: &Secrets, resource_dir: Option<&Path>, data_dir: &Path) -> Result<Brain, String> {
    std::fs::create_dir_all(data_dir).map_err(|e| format!("cannot create {}: {e}", data_dir.display()))?;
    let has_key = |k: &str| secrets.has(k);
    let config = data_dir.join("brain.toml");
    std::fs::write(&config, settings::brain_toml(s, &data_dir.join("brain"), &has_key, crate::speech::best_ready()))
        .map_err(|e| format!("cannot write {}: {e}", config.display()))?;

    let (python, bundled) = find_python(resource_dir);
    let addr = free_port()?;
    let token = owner::new_token();
    let mut cmd = Command::new(&python);
    if bundled {
        // Isolated: user site-packages, PYTHONPATH and PYTHONUSERBASE cannot
        // load code into the bundled brain.
        cmd.arg("-I");
    }
    cmd.args(["-B", "-m", "freefall.cli", "serve", "--host"])
        .arg(addr.ip().to_string())
        .arg("--port")
        .arg(addr.port().to_string())
        .arg("--config")
        .arg(&config)
        // The brain exits when its stdin closes, so none outlives the app.
        .env("FREEFALL_EXIT_WITH_APP", "1")
        .env("FREEFALL_OWNER_TOKEN", &token)
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1")
        .env_remove("FREEFALL_HF_ENDPOINT");
    for name in settings::KEY_ENVS {
        cmd.env_remove(name);
        // LocModel uses the compatible protocol but must not receive the
        // separate credential configured for a custom OpenAI endpoint.
        if *name == "OPENAI_COMPATIBLE_API_KEY" && s.vendor == "locmodel" {
            continue;
        }
        if let Some(v) = secrets.get(name) {
            cmd.env(name, v);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let started = StartedBrain::start(cmd, addr, START_WAIT).map_err(|e| {
        if bundled {
            e
        } else {
            format!(
                "{e}\n没有找到随安装包附带的大脑（brain\\python）。开发环境请设置 FREEFALL_PYTHON 指向装好 freefall 的 Python（pip install -e .）。"
            )
        }
    })?;
    Ok(Brain {
        started,
        url: format!("ws://{addr}/v1/session"),
        token,
        python,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_ports_are_loopback() {
        let a = free_port().unwrap();
        assert!(a.ip().is_loopback());
        assert_ne!(a.port(), 0);
    }

    #[test]
    fn freefall_python_wins() {
        // SAFETY: tests in this module do not read the variable concurrently.
        unsafe { std::env::set_var("FREEFALL_PYTHON", "/opt/py/bin/python") };
        assert_eq!(find_python(None), (PathBuf::from("/opt/py/bin/python"), false));
        unsafe { std::env::remove_var("FREEFALL_PYTHON") };
    }
}
