//! API keys in Windows Credential Manager (service "Freefall", one entry per
//! environment variable name). They are handed to the brain process in its
//! environment and never written to a file. On other systems (development)
//! keyring's own store is used; if it fails, keys last for this run only.

use std::collections::HashMap;
use std::sync::Mutex;

const SERVICE: &str = "Freefall";

pub struct Secrets {
    /// Keys whose store failed, kept in memory for this run.
    fallback: Mutex<HashMap<String, String>>,
}

impl Default for Secrets {
    fn default() -> Self {
        Self::new()
    }
}

impl Secrets {
    pub fn new() -> Self {
        Secrets {
            fallback: Mutex::new(HashMap::new()),
        }
    }

    fn entry(name: &str) -> Option<keyring::Entry> {
        keyring::Entry::new(SERVICE, name).ok()
    }

    pub fn get(&self, name: &str) -> Option<String> {
        if let Some(v) = self.fallback.lock().ok()?.get(name).cloned() {
            return Some(v).filter(|v| !v.is_empty());
        }
        Self::entry(name)?.get_password().ok().filter(|v| !v.trim().is_empty())
    }

    pub fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    /// Store `value`, or delete the key when it is empty. Ok(false): kept in
    /// memory only (the system store refused).
    pub fn set(&self, name: &str, value: &str) -> Result<bool, String> {
        let value = value.trim();
        let stored = match Self::entry(name) {
            Some(e) if value.is_empty() => match e.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => true,
                Err(_) => false,
            },
            Some(e) => e.set_password(value).is_ok(),
            None => false,
        };
        let mut mem = self.fallback.lock().map_err(|_| "key store lock")?;
        if stored {
            mem.remove(name);
        } else {
            mem.insert(name.to_string(), value.to_string());
        }
        Ok(stored)
    }
}
