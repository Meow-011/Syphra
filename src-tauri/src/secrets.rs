//! The system's credential store, where the proxy's password is kept: Windows
//! Credential Manager, the macOS Keychain, or the Secret Service (GNOME Keyring,
//! KWallet) on Linux. See `syphra_core::proxy_auth` for when it's used.

use syphra_core::PasswordStore;

/// The entry's names: it shows as "Syphra" in Keychain Access and as
/// "proxy.Syphra" in Credential Manager.
const SERVICE: &str = "Syphra";
const ACCOUNT: &str = "proxy";

pub struct SystemKeychain;

fn entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, ACCOUNT).map_err(|e| e.to_string())
}

impl PasswordStore for SystemKeychain {
    fn get(&self) -> Result<Option<String>, String> {
        match entry()?.get_password() {
            Ok(password) => Ok(Some(password)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn set(&self, password: &str) -> Result<(), String> {
        entry()?.set_password(password).map_err(|e| e.to_string())
    }

    fn delete(&self) -> Result<(), String> {
        match entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}
