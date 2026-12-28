//! The proxy's password: kept in the system's credential store rather than the
//! settings, and put back into the proxy's address only for the runs that use it.
//!
//! The settings hold the address without the password (`http://name@host:port`).
//! A password typed into the address (`http://name:password@host:port`) moves to
//! the store when the settings are saved, and one already in the settings moves
//! when Syphra starts. Where no store can be used, it stays in the address, as it
//! always did. Changing the proxy's address forgets its password, and the store
//! keeps it with the address it belongs to, so it's never sent to a different
//! proxy, even when the settings change without Syphra.

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use url::Url;

/// Somewhere to keep one password: the system's credential store, in the app.
/// Calls may block (and on macOS wait for the user to allow access).
pub trait PasswordStore: Send + Sync {
    /// The password, or `None` if none is kept.
    fn get(&self) -> Result<Option<String>, String>;
    fn set(&self, password: &str) -> Result<(), String>;
    /// Remove it. Removing one that isn't there is not an error.
    fn delete(&self) -> Result<(), String>;
}

/// Where the proxy's password is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum PasswordPlace {
    /// There's no password.
    #[default]
    None,
    /// In the system's credential store.
    Keychain,
    /// In the settings, as part of the proxy's address: no credential store
    /// could be used.
    Settings,
}

/// The proxy as the settings hold it, and as runs use it. Its `Debug` leaves the
/// password out.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct ProxyAuth {
    /// The address in the settings: without the password unless `place` is
    /// [`PasswordPlace::Settings`].
    pub stored: Option<String>,
    /// The address runs use, password included.
    pub effective: Option<String>,
    pub place: PasswordPlace,
}

impl std::fmt::Debug for ProxyAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let bare = |p: &Option<String>| {
            p.as_deref()
                .map(|p| split_password(p).map_or_else(|| p.to_owned(), |(bare, _)| bare))
        };
        f.debug_struct("ProxyAuth")
            .field("stored", &bare(&self.stored))
            .field("effective", &bare(&self.effective))
            .field("place", &self.place)
            .finish()
    }
}

impl ProxyAuth {
    /// A proxy without a password (or one whose password isn't known yet).
    pub fn plain(proxy: Option<&str>) -> Self {
        let proxy = trimmed(proxy).map(str::to_owned);
        Self {
            stored: proxy.clone(),
            effective: proxy,
            place: PasswordPlace::None,
        }
    }
}

fn trimmed(proxy: Option<&str>) -> Option<&str> {
    proxy.map(str::trim).filter(|p| !p.is_empty())
}

/// The `scheme://`, the user name and password part, and the rest of `proxy` (the
/// host onwards). The part ends at the last `@` before the address's path, as URL
/// parsers read it.
fn parts(proxy: &str) -> Option<(&str, Option<&str>, &str)> {
    let start = proxy.find("://")? + 3;
    let (scheme, rest) = proxy.split_at(start);
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    Some(match authority.rfind('@') {
        Some(at) => (scheme, Some(&rest[..at]), &rest[at + 1..]),
        None => (scheme, None, rest),
    })
}

/// `proxy` without its password, and the password as it was written (escapes and
/// all). `None` when the address has no password.
pub fn split_password(proxy: &str) -> Option<(String, String)> {
    let (scheme, userinfo, host) = parts(proxy.trim())?;
    let (user, password) = userinfo?.split_once(':')?;
    if password.is_empty() {
        return None;
    }
    let bare = if user.is_empty() {
        format!("{scheme}{host}")
    } else {
        format!("{scheme}{user}@{host}")
    };
    Some((bare, password.to_owned()))
}

/// `proxy` with `password` (as [`split_password`] gave it) written back in, in
/// place of any it has.
pub fn join_password(proxy: &str, password: &str) -> String {
    let proxy = proxy.trim();
    match parts(proxy) {
        Some((scheme, userinfo, host)) => {
            let user = userinfo.map_or("", |u| u.split(':').next().unwrap_or(""));
            format!("{scheme}{user}:{password}@{host}")
        }
        None => proxy.to_owned(),
    }
}

/// What a password belongs to: the proxy's address without it, written the same
/// way however the user typed it (letter case, a default port, a final slash).
fn identity(proxy: &str) -> Option<String> {
    let bare = split_password(proxy).map_or_else(|| proxy.trim().to_owned(), |(bare, _)| bare);
    Url::parse(&bare).ok().map(String::from)
}

/// What the credential store holds: the password, with the proxy it belongs to
/// (its [`identity`]). Syphra 1.2 and earlier kept the password alone.
#[derive(Serialize, Deserialize)]
struct Kept {
    proxy: String,
    password: String,
}

impl Kept {
    fn encode(proxy: &str, password: &str) -> String {
        serde_json::json!({ "proxy": proxy, "password": password }).to_string()
    }

    fn decode(secret: &str) -> Option<Self> {
        serde_json::from_str(secret).ok()
    }
}

/// Keep `password` in `store`. Where that fails, it stays in the address.
fn keep(bare: String, full: &str, password: &str, store: &dyn PasswordStore) -> ProxyAuth {
    let owner = identity(&bare).unwrap_or_else(|| bare.clone());
    match store.set(&Kept::encode(&owner, password)) {
        Ok(()) => ProxyAuth {
            stored: Some(bare),
            effective: Some(full.to_owned()),
            place: PasswordPlace::Keychain,
        },
        Err(e) => {
            tracing::warn!(error = %e, "no credential store; the proxy's password stays in the settings");
            ProxyAuth {
                stored: Some(full.to_owned()),
                effective: Some(full.to_owned()),
                place: PasswordPlace::Settings,
            }
        }
    }
}

fn delete_kept(current: &ProxyAuth, store: &dyn PasswordStore) {
    if current.place == PasswordPlace::Keychain
        && let Err(e) = store.delete()
    {
        tracing::warn!(error = %e, "could not remove the proxy's password from the credential store");
    }
}

/// The proxy when Syphra starts: a password in the settings moves to `store` (the
/// caller saves the new `stored`), and the one in `store` goes into the address
/// runs use, if it belongs to that proxy.
pub fn load(stored: Option<&str>, store: &dyn PasswordStore) -> ProxyAuth {
    let Some(proxy) = trimmed(stored) else {
        return ProxyAuth::default();
    };
    if let Some((bare, password)) = split_password(proxy) {
        return keep(bare, proxy, &password, store);
    }
    match store.get() {
        Ok(Some(secret)) => match kept_for(proxy, secret, store) {
            Some(password) => ProxyAuth {
                stored: Some(proxy.to_owned()),
                effective: Some(join_password(proxy, &password)),
                place: PasswordPlace::Keychain,
            },
            None => ProxyAuth::plain(Some(proxy)),
        },
        Ok(None) => ProxyAuth::plain(Some(proxy)),
        Err(e) => {
            tracing::warn!(error = %e, "cannot read the proxy's password from the credential store");
            ProxyAuth::plain(Some(proxy))
        }
    }
}

/// The password in `secret`, what `store` holds, if it belongs to `proxy`.
fn kept_for(proxy: &str, secret: String, store: &dyn PasswordStore) -> Option<String> {
    let owner = identity(proxy);
    match Kept::decode(&secret) {
        Some(kept) if owner.as_deref() == Some(kept.proxy.as_str()) => Some(kept.password),
        // The settings were changed without Syphra, or forgetting the password
        // failed: it isn't sent to a proxy it wasn't given for.
        Some(_) => {
            tracing::warn!(
                "the proxy's password in the credential store is for another proxy; not using it"
            );
            None
        }
        // Kept by Syphra 1.2 or earlier, for the proxy then in the settings,
        // which is still this one: it's tied to it from now on.
        None => {
            if let Some(owner) = owner
                && let Err(e) = store.set(&Kept::encode(&owner, &secret))
            {
                tracing::warn!(error = %e, "could not update the proxy's password in the credential store");
            }
            Some(secret)
        }
    }
}

/// The proxy after the user saved `new`, an address with or without a password,
/// in place of `current`.
pub fn save(current: &ProxyAuth, new: Option<&str>, store: &dyn PasswordStore) -> ProxyAuth {
    let new = trimmed(new);
    if new == current.stored.as_deref() {
        return current.clone();
    }
    let Some(proxy) = new else {
        delete_kept(current, store);
        return ProxyAuth::default();
    };
    if let Some((bare, password)) = split_password(proxy) {
        return keep(bare, proxy, &password, store);
    }
    // The same proxy written another way keeps its password. One that was in the
    // address and has been taken out of it is gone, as the user meant.
    let id = identity(proxy);
    let same = id.is_some() && id == current.stored.as_deref().and_then(identity);
    let kept = current.effective.as_deref().and_then(split_password);
    if same
        && current.place == PasswordPlace::Keychain
        && let Some((_, password)) = kept
    {
        return ProxyAuth {
            stored: Some(proxy.to_owned()),
            effective: Some(join_password(proxy, &password)),
            place: PasswordPlace::Keychain,
        };
    }
    delete_kept(current, store);
    ProxyAuth::plain(Some(proxy))
}

/// The proxy without its password, which `store` no longer keeps.
pub fn forget(current: &ProxyAuth, store: &dyn PasswordStore) -> ProxyAuth {
    delete_kept(current, store);
    let bare = trimmed(current.stored.as_deref())
        .map(|p| split_password(p).map_or_else(|| p.to_owned(), |(bare, _)| bare));
    ProxyAuth::plain(bare.as_deref())
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// A store in memory, or one that's missing (`broken`).
    #[derive(Default)]
    struct Memory {
        password: Mutex<Option<String>>,
        broken: bool,
    }

    impl Memory {
        fn holding(password: &str) -> Self {
            Self {
                password: Mutex::new(Some(password.to_owned())),
                broken: false,
            }
        }

        fn broken() -> Self {
            Self {
                password: Mutex::new(None),
                broken: true,
            }
        }

        /// The password held, without the proxy it belongs to.
        fn kept(&self) -> Option<String> {
            let secret = self.password.lock().unwrap().clone()?;
            Some(Kept::decode(&secret).map_or(secret, |kept| kept.password))
        }
    }

    impl PasswordStore for Memory {
        fn get(&self) -> Result<Option<String>, String> {
            if self.broken {
                return Err("no store".into());
            }
            Ok(self.password.lock().unwrap().clone())
        }

        fn set(&self, password: &str) -> Result<(), String> {
            if self.broken {
                return Err("no store".into());
            }
            *self.password.lock().unwrap() = Some(password.to_owned());
            Ok(())
        }

        fn delete(&self) -> Result<(), String> {
            if self.broken {
                return Err("no store".into());
            }
            *self.password.lock().unwrap() = None;
            Ok(())
        }
    }

    #[test]
    fn takes_a_password_out_of_an_address_and_puts_it_back() {
        let cases = [
            (
                "http://ann:s3cret@10.0.0.1:3128",
                "http://ann@10.0.0.1:3128",
                "s3cret",
            ),
            (
                "socks5://ann:pa%40ss@host:1080/",
                "socks5://ann@host:1080/",
                "pa%40ss",
            ),
            ("http://ann:a:b@host", "http://ann@host", "a:b"),
            ("http://ann:p@ss@host:8080", "http://ann@host:8080", "p@ss"),
            ("http://:only@host", "http://host", "only"),
            (" http://ann:x@host ", "http://ann@host", "x"),
        ];
        for (full, bare, password) in cases {
            let (got_bare, got_password) = split_password(full).unwrap();
            assert_eq!(
                (got_bare.as_str(), got_password.as_str()),
                (bare, password),
                "{full}"
            );
            assert_eq!(join_password(bare, password), full.trim(), "{full}");
        }
        for none in [
            "http://host:3128",
            "http://ann@host",
            "http://ann:@host",
            "nonsense",
        ] {
            assert_eq!(split_password(none), None, "{none}");
        }
        // An @ in the path isn't part of the address's user name.
        assert_eq!(split_password("http://host/a:b@c"), None);
        assert_eq!(
            join_password("http://ann:old@host", "new"),
            "http://ann:new@host"
        );
    }

    #[test]
    fn moves_a_password_from_the_settings_to_the_store_at_startup() {
        let store = Memory::default();
        let auth = load(Some("http://ann:s3cret@host:3128"), &store);
        assert_eq!(auth.stored.as_deref(), Some("http://ann@host:3128"));
        assert_eq!(
            auth.effective.as_deref(),
            Some("http://ann:s3cret@host:3128")
        );
        assert_eq!(auth.place, PasswordPlace::Keychain);
        assert_eq!(store.kept().as_deref(), Some("s3cret"));

        // Next time it comes from the store.
        assert_eq!(load(auth.stored.as_deref(), &store), auth);
        // No proxy: the store isn't asked at all.
        assert_eq!(load(None, &Memory::broken()), ProxyAuth::default());
    }

    #[test]
    fn keeps_the_password_in_the_settings_without_a_store() {
        let store = Memory::broken();
        let auth = load(Some("http://ann:s3cret@host"), &store);
        assert_eq!(auth.stored.as_deref(), Some("http://ann:s3cret@host"));
        assert_eq!(auth.effective, auth.stored);
        assert_eq!(auth.place, PasswordPlace::Settings);

        // An unreadable store leaves the proxy usable, without a password.
        let auth = load(Some("http://ann@host"), &store);
        assert_eq!(auth, ProxyAuth::plain(Some("http://ann@host")));
    }

    #[test]
    fn saving_moves_new_passwords_and_forgets_them_with_the_proxy() {
        let store = Memory::default();
        let none = ProxyAuth::default();
        let auth = save(&none, Some("http://ann:one@host:3128"), &store);
        assert_eq!(auth.stored.as_deref(), Some("http://ann@host:3128"));
        assert_eq!(auth.place, PasswordPlace::Keychain);
        assert_eq!(store.kept().as_deref(), Some("one"));

        // Saving what's shown again changes nothing.
        assert_eq!(save(&auth, Some("http://ann@host:3128 "), &store), auth);
        // The same proxy written differently keeps its password.
        let same = save(&auth, Some("HTTP://ann@HOST:3128/"), &store);
        assert_eq!(same.effective.as_deref(), Some("HTTP://ann:one@HOST:3128/"));
        assert_eq!(store.kept().as_deref(), Some("one"));
        // A new password replaces the old one.
        let replaced = save(&same, Some("http://ann:two@host:3128"), &store);
        assert_eq!(
            replaced.effective.as_deref(),
            Some("http://ann:two@host:3128")
        );
        assert_eq!(store.kept().as_deref(), Some("two"));

        // Another proxy never gets it.
        let other = save(&replaced, Some("http://ann@elsewhere:3128"), &store);
        assert_eq!(other, ProxyAuth::plain(Some("http://ann@elsewhere:3128")));
        assert_eq!(store.kept(), None);

        // Clearing the proxy clears its password.
        let auth = save(&none, Some("http://ann:three@host"), &store);
        assert_eq!(save(&auth, Some("  "), &store), ProxyAuth::default());
        assert_eq!(store.kept(), None);
    }

    #[test]
    fn a_kept_password_goes_only_to_its_own_proxy() {
        let store = Memory::default();
        let auth = save(
            &ProxyAuth::default(),
            Some("http://ann:s3cret@host:3128"),
            &store,
        );
        assert_eq!(auth.place, PasswordPlace::Keychain);
        // The settings changed without Syphra (or forgetting it failed): another
        // proxy doesn't get the password.
        let elsewhere = "http://ann@elsewhere:3128";
        assert_eq!(
            load(Some(elsewhere), &store),
            ProxyAuth::plain(Some(elsewhere))
        );
        // Its own does, however it's written.
        assert_eq!(
            load(Some("HTTP://ann@HOST:3128/"), &store)
                .effective
                .as_deref(),
            Some("HTTP://ann:s3cret@HOST:3128/")
        );

        // One kept by Syphra 1.2 or earlier, the password alone, belongs to the
        // proxy in the settings, and is tied to it from then on.
        let old = Memory::holding("legacy");
        let auth = load(Some("http://ann@host"), &old);
        assert_eq!(auth.effective.as_deref(), Some("http://ann:legacy@host"));
        assert_eq!(old.kept().as_deref(), Some("legacy"));
        assert_eq!(
            load(Some("http://ann@other"), &old),
            ProxyAuth::plain(Some("http://ann@other"))
        );
    }

    #[test]
    fn a_password_taken_out_of_the_address_is_gone() {
        let store = Memory::broken();
        let inline = load(Some("http://ann:s3cret@host"), &store);
        assert_eq!(inline.place, PasswordPlace::Settings);
        let auth = save(&inline, Some("http://ann@host"), &store);
        assert_eq!(auth, ProxyAuth::plain(Some("http://ann@host")));
    }

    #[test]
    fn debug_output_leaves_the_password_out() {
        let auth = load(Some("http://ann:s3cret@host"), &Memory::default());
        let shown = format!("{auth:?}");
        assert!(!shown.contains("s3cret"), "{shown}");
        assert!(shown.contains("http://ann@host"), "{shown}");
    }

    #[test]
    fn forgetting_removes_the_password_wherever_it_is() {
        let store = Memory::holding("s3cret");
        let auth = load(Some("http://ann@host"), &store);
        assert_eq!(auth.place, PasswordPlace::Keychain);
        assert_eq!(
            forget(&auth, &store),
            ProxyAuth::plain(Some("http://ann@host"))
        );
        assert_eq!(store.kept(), None);

        let inline = load(Some("http://ann:s3cret@host"), &Memory::broken());
        assert_eq!(
            forget(&inline, &Memory::broken()),
            ProxyAuth::plain(Some("http://ann@host"))
        );
    }
}
