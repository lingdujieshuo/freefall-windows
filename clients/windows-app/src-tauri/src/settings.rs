//! What the user picks in Settings, saved as JSON in the app's config folder
//! (%APPDATA%\com.freefall.windows\settings.json). API keys are not here:
//! they live in Windows Credential Manager (see `secrets`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The model vendors the settings page offers, with the key each one needs.
/// `env` is the variable the brain reads; empty for servers that need none.
pub struct Vendor {
    pub id: &'static str,
    /// The brain's vendor for this choice (LocModel speaks the OpenAI API).
    pub brain: &'static str,
    pub env: &'static str,
    pub default_model: &'static str,
    /// Needs a base URL (a server on this computer or a compatible API).
    pub base_url: Option<&'static str>,
}

pub const VENDORS: &[Vendor] = &[
    // LocModel (locmodel.com) runs llama.cpp on this computer with an
    // OpenAI-compatible API, by default on 127.0.0.1:8686.
    Vendor {
        id: "locmodel",
        brain: "openai-compatible",
        env: "",
        default_model: "local",
        base_url: Some("http://127.0.0.1:8686/v1"),
    },
    Vendor { id: "openrouter", brain: "openrouter", env: "OPENROUTER_API_KEY", default_model: "google/gemini-3.1-flash-lite", base_url: None },
    Vendor { id: "openai", brain: "openai", env: "OPENAI_API_KEY", default_model: "gpt-6.1-terra", base_url: None },
    Vendor { id: "anthropic", brain: "anthropic", env: "ANTHROPIC_API_KEY", default_model: "claude-haiku-5-5", base_url: None },
    Vendor { id: "gemini", brain: "gemini", env: "GEMINI_API_KEY", default_model: "gemini-3.1-flash-lite", base_url: None },
    Vendor { id: "deepseek", brain: "deepseek", env: "DEEPSEEK_API_KEY", default_model: "deepseek-flash", base_url: None },
    Vendor { id: "ollama", brain: "ollama", env: "", default_model: "qwen3-vl:8b", base_url: Some("http://localhost:11434/v1") },
    Vendor { id: "lmstudio", brain: "lmstudio", env: "", default_model: "qwen3-vl-8b", base_url: Some("http://localhost:1234/v1") },
    Vendor {
        id: "openai-compatible",
        brain: "openai-compatible",
        env: "OPENAI_COMPATIBLE_API_KEY",
        default_model: "",
        base_url: Some("http://localhost:8000/v1"),
    },
    Vendor { id: "fake", brain: "fake", env: "", default_model: "demo", base_url: None },
];

/// Credential names allowed for the planner, decision model and speech.
pub const KEY_ENVS: &[&str] = &[
    "OPENROUTER_API_KEY",
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
    "GEMINI_API_KEY",
    "DEEPSEEK_API_KEY",
    "OPENAI_COMPATIBLE_API_KEY",
];

pub fn vendor(id: &str) -> Option<&'static Vendor> {
    VENDORS.iter().find(|v| v.id == id)
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Interface preferences, independent of the speech recognition language.
    pub language: String,
    pub theme: String,
    /// A vendor id from [`VENDORS`].
    pub vendor: String,
    pub model: String,
    /// For ollama, lmstudio and openai-compatible.
    pub base_url: String,
    /// `local` (offline heuristics), `same` (structured answers from the
    /// planner), or any `--decider` string.
    pub decider: String,
    /// Speech-to-text: `auto` (by the keys set), `off`, or any `--stt` string.
    pub stt: String,
    /// ISO 639-1, `zh` by default.
    pub stt_language: String,
    /// dry-run, guide, background or drive.
    pub mode: String,
    /// The user read and accepted what Drive mode does.
    pub drive_accepted: bool,
    /// Hold to talk.
    pub talk_shortcut: String,
    /// Show or hide the panel.
    pub panel_shortcut: String,
    /// The longest a task may run, in seconds.
    pub task_seconds: u64,
    /// Show the companion and drawings on screen.
    pub overlay: bool,
    /// Existing main-panel preference. Windows applies it to all capture clients.
    pub hide_from_capture: bool,
    /// Allow the separate, click-through companion window in recordings.
    pub record_overlay: bool,
    /// Download speech models through hf-mirror.com (mainland China).
    pub speech_mirror: bool,
    /// How the planner writes X Y: auto (by model), pixels or norm1000.
    pub coords: String,
    /// The brain writes one local JSONL log per session (brain\runs), for
    /// finding out why a task failed. Never sent anywhere.
    pub log_sessions: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: "zh-CN".into(),
            theme: "system".into(),
            vendor: "locmodel".into(),
            model: "local".into(),
            base_url: String::new(),
            decider: "local".into(),
            stt: "auto".into(),
            stt_language: "zh".into(),
            mode: "dry-run".into(),
            drive_accepted: false,
            talk_shortcut: "Ctrl+Alt+Space".into(),
            panel_shortcut: "Ctrl+Alt+F".into(),
            task_seconds: 180,
            overlay: true,
            hide_from_capture: true,
            record_overlay: false,
            speech_mirror: false,
            coords: "auto".into(),
            log_sessions: true,
        }
    }
}

impl Settings {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join("settings.json")
    }

    /// The saved settings, or the defaults when there are none or they do
    /// not parse (the broken file is kept as settings.json.bad).
    pub fn load(dir: &Path) -> Settings {
        let path = Self::path(dir);
        match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Settings>(&text) {
                Ok(s) => s.normalized(),
                Err(_) => {
                    let _ = std::fs::rename(&path, path.with_extension("json.bad"));
                    Settings::default()
                }
            },
            Err(_) => Settings::default(),
        }
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let path = Self::path(dir);
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, &path).map_err(|e| format!("cannot write {}: {e}", path.display()))
    }

    /// Values the app can use: unknown vendors and modes fall back, numbers
    /// stay in range.
    pub fn normalized(mut self) -> Settings {
        let d = Settings::default();
        if !matches!(self.language.as_str(), "zh-CN" | "zh-TW" | "en") {
            self.language = d.language;
        }
        if !matches!(self.theme.as_str(), "system" | "light" | "dark") {
            self.theme = d.theme;
        }
        if vendor(&self.vendor).is_none() {
            self.vendor = d.vendor;
            self.model = d.model;
        }
        if !matches!(self.mode.as_str(), "dry-run" | "guide" | "background" | "drive") {
            self.mode = d.mode;
        }
        if self.mode == "drive" && !self.drive_accepted {
            self.mode = "dry-run".into();
        }
        self.task_seconds = self.task_seconds.clamp(10, 1800);
        if !matches!(self.coords.as_str(), "auto" | "pixels" | "norm1000") {
            self.coords = "auto".into();
        }
        for s in [&mut self.decider, &mut self.stt] {
            *s = s.trim().to_string();
        }
        if self.decider.is_empty() {
            self.decider = d.decider;
        }
        if self.stt.is_empty() {
            self.stt = d.stt;
        }
        self
    }

    /// `vendor:model` for the brain's `provider`.
    pub fn provider(&self) -> String {
        let model = self.model.trim();
        let model = if model.is_empty() {
            vendor(&self.vendor).map_or("", |v| v.default_model)
        } else {
            model
        };
        let brain = vendor(&self.vendor).map_or(self.vendor.as_str(), |v| v.brain);
        format!("{brain}:{model}")
    }

    /// The brain's `decider`.
    pub fn decider_spec(&self) -> String {
        match self.decider.as_str() {
            "same" => format!("structured:{}", self.provider()),
            other => other.to_string(),
        }
    }

    /// A planner on this computer: its screenshots never leave it, so voice
    /// should not either.
    pub fn local_planner(&self) -> bool {
        matches!(self.vendor.as_str(), "locmodel" | "ollama" | "lmstudio")
    }

    /// The brain's `stt`. `auto`: with a planner on this computer, an
    /// installed on-device model (else voice is off); with a hosted planner,
    /// the first hosted speech-to-text the user has a key for, then an
    /// on-device model. `local` is the best installed on-device model.
    pub fn stt_spec(&self, has_key: &dyn Fn(&str) -> bool, local: Option<&str>) -> String {
        if self.stt != "auto" {
            return self.stt.clone();
        }
        if self.vendor == "fake" {
            return "fake:search".into();
        }
        if self.local_planner() {
            return local.unwrap_or("off").to_string();
        }
        if has_key("OPENAI_API_KEY") {
            "openai:gpt-4o-mini-transcribe".into()
        } else if has_key("DEEPSEEK_API_KEY") {
            "deepseek:asr".into()
        } else if has_key("GEMINI_API_KEY") {
            "gemini:gemini-3.1-flash-lite".into()
        } else {
            local.unwrap_or("off").to_string()
        }
    }

    /// The base URL for this vendor, when it takes one.
    pub fn base_url_for_vendor(&self) -> Option<(String, String)> {
        let v = vendor(&self.vendor)?;
        let default = v.base_url?;
        let url = self.base_url.trim();
        Some((v.brain.to_string(), if url.is_empty() { default.to_string() } else { url.to_string() }))
    }
}

/// A TOML basic string.
fn toml_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The brain's config file for these settings. Keys are never written here:
/// the brain reads them from its environment.
pub fn brain_toml(s: &Settings, data_dir: &Path, has_key: &dyn Fn(&str) -> bool, local_stt: Option<&str>) -> String {
    let mut t = String::new();
    t.push_str("# Written by Freefall for Windows. Changes are overwritten from Settings.\n");
    t.push_str(&format!("provider = {}\n", toml_str(&s.provider())));
    t.push_str(&format!("decider = {}\n", toml_str(&s.decider_spec())));
    t.push_str(&format!("stt = {}\n", toml_str(&s.stt_spec(has_key, local_stt))));
    if !s.stt_language.trim().is_empty() {
        t.push_str(&format!("stt_language = {}\n", toml_str(s.stt_language.trim())));
    }
    t.push_str(&format!("coordinate_space = {}\n", toml_str(&s.coords)));
    t.push_str(&format!("max_seconds = {}\n", s.task_seconds));
    t.push_str(&format!("log_sessions = {}\n", s.log_sessions));
    t.push_str(&format!("data_dir = {}\n", toml_str(&data_dir.to_string_lossy())));
    t.push_str(&format!("runs_dir = {}\n", toml_str(&data_dir.join("runs").to_string_lossy())));
    if let Some((vendor, url)) = s.base_url_for_vendor() {
        t.push_str("\n[base_urls]\n");
        t.push_str(&format!("{} = {}\n", toml_str(&vendor), toml_str(&url)));
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_is_independent_of_speech_and_old_preferences() {
        let mut s: Settings = serde_json::from_str(r#"{"stt_language":"ja","vendor":"locmodel"}"#).unwrap();
        assert_eq!((&*s.language, &*s.theme), ("zh-CN", "system"));
        s.language = "en".into();
        s.theme = "light".into();
        let mut loaded = serde_json::from_str::<Settings>(&serde_json::to_string(&s).unwrap()).unwrap().normalized();
        assert_eq!((&*loaded.language, &*loaded.theme, &*loaded.stt_language), ("en", "light", "ja"));
        loaded.language = "zh-TW".into();
        let dir = std::env::temp_dir().join(format!("ff-language-{}", std::process::id()));
        loaded.save(&dir).unwrap();
        assert_eq!(Settings::load(&dir), loaded);
        let _ = std::fs::remove_file(Settings::path(&dir));
        let _ = std::fs::remove_dir(&dir);
        loaded.theme = "unknown".into();
        assert_eq!(loaded.normalized().theme, "system");
        for v in VENDORS {
            assert!(v.env.is_empty() || KEY_ENVS.contains(&v.env));
        }
    }

    #[test]
    fn recording_is_opt_in_and_old_panel_preferences_survive() {
        let defaults: Settings = serde_json::from_str("{}").unwrap();
        assert!(defaults.hide_from_capture && !defaults.record_overlay);
        let mut old: Settings = serde_json::from_str(r#"{"hide_from_capture":false}"#).unwrap();
        assert!(!old.hide_from_capture && !old.record_overlay);
        old.record_overlay = true;
        let saved = serde_json::to_string(&old).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&saved).unwrap(), old);
    }

    #[test]
    fn defaults_round_trip_and_bad_values_fall_back() {
        let dir = std::env::temp_dir().join(format!("ff-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Settings::load(&dir), Settings::default());
        let s = Settings {
            vendor: "deepseek".into(),
            model: "deepseek-flash".into(),
            ..Settings::default()
        };
        s.save(&dir).unwrap();
        assert_eq!(Settings::load(&dir), s);
        std::fs::write(Settings::path(&dir), "{not json").unwrap();
        assert_eq!(Settings::load(&dir), Settings::default());
        assert!(dir.join("settings.json.bad").exists());
        let odd = Settings {
            vendor: "nope".into(),
            mode: "drive".into(),
            drive_accepted: false,
            task_seconds: 0,
            ..Settings::default()
        }
        .normalized();
        assert_eq!((odd.vendor.as_str(), odd.mode.as_str(), odd.task_seconds), ("locmodel", "dry-run", 10));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn specs_for_the_brain() {
        let mut s = Settings::default();
        assert_eq!(s.provider(), "openai-compatible:local", "LocModel by default");
        assert_eq!(
            s.base_url_for_vendor(),
            Some(("openai-compatible".to_string(), "http://127.0.0.1:8686/v1".to_string()))
        );
        s.vendor = "openrouter".into();
        s.model = "google/gemini-3.1-flash-lite".into();
        assert_eq!(s.provider(), "openrouter:google/gemini-3.1-flash-lite");
        s.decider = "same".into();
        assert_eq!(s.decider_spec(), "structured:openrouter:google/gemini-3.1-flash-lite");
        let none = |_: &str| false;
        let deepseek = |k: &str| k == "DEEPSEEK_API_KEY";
        assert_eq!(s.stt_spec(&none, None), "off");
        assert_eq!(s.stt_spec(&deepseek, None), "deepseek:asr");
        assert_eq!(s.stt_spec(&none, Some("whisper:small")), "whisper:small");
        let mut local = Settings::default();
        assert_eq!(local.stt_spec(&deepseek, Some("whisper:turbo")), "whisper:turbo", "LocModel keeps voice here");
        assert_eq!(local.stt_spec(&deepseek, None), "off", "never a hosted service with a local planner");
        local.stt = "deepseek:asr".into();
        assert_eq!(local.stt_spec(&none, None), "deepseek:asr", "unless the user picks one");
        s.stt = "whisper-local".into();
        assert_eq!(s.stt_spec(&none, None), "whisper-local");
        s.vendor = "ollama".into();
        s.model = String::new();
        assert_eq!(s.provider(), "ollama:qwen3-vl:8b");
        assert_eq!(
            s.base_url_for_vendor(),
            Some(("ollama".to_string(), "http://localhost:11434/v1".to_string()))
        );
    }

    #[test]
    fn the_brain_config_is_valid_toml_without_keys() {
        let s = Settings {
            vendor: "openai-compatible".into(),
            model: "qwen\"vl".into(),
            base_url: "https://api.siliconflow.cn/v1".into(),
            ..Settings::default()
        };
        let t = brain_toml(&s, Path::new("C:\\Users\\me\\AppData\\Roaming\\ff"), &|_| true, None);
        assert!(t.contains("provider = \"openai-compatible:qwen\\\"vl\""), "{t}");
        assert!(t.contains("data_dir = \"C:\\\\Users\\\\me\\\\AppData\\\\Roaming\\\\ff\""), "{t}");
        assert!(t.contains("[base_urls]\n\"openai-compatible\" = \"https://api.siliconflow.cn/v1\""), "{t}");
        assert!(!t.to_lowercase().contains("api_key"));
    }
}
