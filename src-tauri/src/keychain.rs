//! The desktop's `Secrets`: the OS credential store (the macOS keychain).
//!
//! Keys are stored under the service "com.midgetmandarin.app" with the
//! provider's name as the account, as they always have been, so keys saved
//! before the engine split still work.

use keyring::Entry;

const SERVICE: &str = "com.midgetmandarin.app";

pub struct Keychain;

fn entry(name: &str) -> Result<Entry, String> {
    Entry::new(SERVICE, name).map_err(|e| e.to_string())
}

impl engine::Secrets for Keychain {
    fn get(&self, name: &str) -> Result<Option<String>, String> {
        match entry(name)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        entry(name)?.set_password(value).map_err(|e| e.to_string())
    }

    fn delete(&self, name: &str) -> Result<(), String> {
        match entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}
