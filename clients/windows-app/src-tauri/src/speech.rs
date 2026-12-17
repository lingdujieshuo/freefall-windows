//! On-device speech-to-text: Whisper models the brain runs with ONNX Runtime
//! (the `local-stt` extra it ships with). The models are downloaded once by
//! the brain itself (`freefall speech-model install`), each file checked
//! against its pinned SHA-256, optionally through a Hugging Face mirror for
//! users in mainland China. After that, voice never leaves the computer.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use serde::Serialize;

pub struct LocalModel {
    pub spec: &'static str,
    pub folder: &'static str,
    pub files: &'static [(&'static str, u64)],
    pub label: &'static str,
    pub size_mb: u32,
}

/// The models offered for Chinese (Whisper is multilingual), best first.
pub const MODELS: &[LocalModel] = &[
    LocalModel {
        spec: "whisper:turbo",
        folder: "whisper-large-v3-turbo-quantized",
        files: &[
            ("config.json", 1332),
            ("vocab.json", 1036558),
            ("added_tokens.json", 34648),
            ("encoder_model_quantized.onnx", 644822195),
            ("decoder_model_merged_quantized.onnx", 439936716),
        ],
        label: "Whisper Turbo（更准，1.1 GB）",
        size_mb: 1085,
    },
    LocalModel {
        spec: "whisper:small",
        folder: "whisper-small-quantized",
        files: &[
            ("config.json", 2227),
            ("vocab.json", 1036584),
            ("added_tokens.json", 34604),
            ("encoder_model_quantized.onnx", 92326160),
            ("decoder_model_merged_quantized.onnx", 156750845),
        ],
        label: "Whisper Small（更快，250 MB）",
        size_mb: 250,
    },
];

pub const MIRROR: &str = "https://hf-mirror.com";

/// Where the brain keeps speech models (as `local_speech.models_root`).
pub fn models_root() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("FREEFALL_MODELS_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    Some(PathBuf::from(home).join(".freefall").join("models"))
}

/// Every file there with its exact size (the brain checked the hashes).
pub fn ready(spec: &str) -> bool {
    let (Some(root), Some(m)) = (models_root(), MODELS.iter().find(|m| m.spec == spec)) else {
        return false;
    };
    let dir = root.join(m.folder);
    m.files
        .iter()
        .all(|(name, size)| std::fs::metadata(dir.join(name)).is_ok_and(|md| md.is_file() && md.len() == *size))
}

/// The best installed model, if any.
pub fn best_ready() -> Option<&'static str> {
    MODELS.iter().map(|m| m.spec).find(|s| ready(s))
}

#[derive(Serialize, Clone, Debug)]
pub struct ModelView {
    pub spec: &'static str,
    pub label: &'static str,
    pub size_mb: u32,
    pub ready: bool,
}

pub fn list() -> Vec<ModelView> {
    MODELS
        .iter()
        .map(|m| ModelView {
            spec: m.spec,
            label: m.label,
            size_mb: m.size_mb,
            ready: ready(m.spec),
        })
        .collect()
}

/// One line of `freefall speech-model install`: progress 0..1, done, or an error.
#[derive(Debug, PartialEq)]
pub enum InstallLine {
    Progress(f64),
    Ready,
    Error(String),
    Other,
}

pub fn parse_line(line: &str) -> InstallLine {
    let line = line.trim();
    if let Some(p) = line.strip_prefix("progress ") {
        return p.trim().parse().map_or(InstallLine::Other, InstallLine::Progress);
    }
    if line == "ready" {
        return InstallLine::Ready;
    }
    if let Some(e) = line.strip_prefix("error ") {
        return InstallLine::Error(e.to_string());
    }
    InstallLine::Other
}

/// Start the brain's model download. Lines go to `on_line` as they come;
/// returns once the process ends (Ok when the model is ready).
pub fn install(
    python: &PathBuf,
    isolated: bool,
    spec: &str,
    mirror: bool,
    on_line: impl Fn(InstallLine),
    child_slot: &std::sync::Mutex<Option<Child>>,
) -> Result<(), String> {
    if !MODELS.iter().any(|m| m.spec == spec) {
        return Err(format!("unknown speech model {spec}"));
    }
    let mut cmd = Command::new(python);
    if isolated {
        cmd.arg("-I");
    }
    cmd.args(["-B", "-m", "freefall.cli", "speech-model", "install", spec])
        .env("PYTHONIOENCODING", "utf-8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if mirror {
        cmd.env("FREEFALL_HF_ENDPOINT", MIRROR);
    } else {
        cmd.env_remove("FREEFALL_HF_ENDPOINT");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| format!("cannot start the brain's Python: {e}"))?;
    let stdout = child.stdout.take().ok_or("no output")?;
    let stderr = child.stderr.take();
    if let Ok(mut slot) = child_slot.lock() {
        *slot = Some(child);
    }
    let err_text = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(e) = stderr {
            for line in BufReader::new(e).lines().map_while(Result::ok) {
                s.push_str(&line);
                s.push('\n');
            }
        }
        s
    });
    let mut result: Result<(), String> = Err("下载没有完成".into());
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        match parse_line(&line) {
            InstallLine::Ready => result = Ok(()),
            InstallLine::Error(e) => result = Err(e.clone()),
            _ => {}
        }
        on_line(parse_line(&line));
    }
    let status = child_slot
        .lock()
        .ok()
        .and_then(|mut s| s.take())
        .and_then(|mut c| c.wait().ok());
    let err = err_text.join().unwrap_or_default();
    match (&result, status) {
        (Ok(()), _) => Ok(()),
        (Err(e), _) if !err.trim().is_empty() && e == "下载没有完成" => {
            Err(err.lines().last().unwrap_or_default().to_string())
        }
        (Err(e), _) => Err(e.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_install_lines() {
        assert_eq!(parse_line("progress 0.42"), InstallLine::Progress(0.42));
        assert_eq!(parse_line("ready\n"), InstallLine::Ready);
        assert_eq!(
            parse_line("error Download failed (ConnectError)."),
            InstallLine::Error("Download failed (ConnectError).".into())
        );
        assert_eq!(parse_line("whatever"), InstallLine::Other);
    }

    #[test]
    fn a_model_is_ready_only_with_every_file_at_its_size() {
        let root = std::env::temp_dir().join(format!("ff-speech-{}", std::process::id()));
        let m = &MODELS[1];
        let dir = root.join(m.folder);
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: only this test reads FREEFALL_MODELS_DIR.
        unsafe { std::env::set_var("FREEFALL_MODELS_DIR", &root) };
        assert!(!ready(m.spec));
        for (name, size) in m.files.iter().take(3) {
            std::fs::write(dir.join(name), vec![0u8; *size as usize]).unwrap();
        }
        assert!(!ready(m.spec), "the big files are missing");
        for (name, size) in m.files.iter().skip(3) {
            let f = std::fs::File::create(dir.join(name)).unwrap();
            f.set_len(*size).unwrap();
        }
        assert!(ready(m.spec));
        assert_eq!(best_ready(), Some("whisper:small"));
        unsafe { std::env::remove_var("FREEFALL_MODELS_DIR") };
        let _ = std::fs::remove_dir_all(&root);
    }
}
