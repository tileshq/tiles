//! Where Tiles finds the Omni instance and key (ADR-008, ADR-013, ADR-071):
//! first `TILES_OMNI_URL` and `TILES_OMNI_API_KEY` as a pair, then the macOS
//! Keychain, then the Omni CLI's `OMNI_BASE_URL` and `OMNI_API_TOKEN` as a
//! pair, never mixing a URL from one source with a key from another.
//! Never a file Tiles writes, the intent, or a command-line argument.
//!
//! In the Keychain the key sits under an account that names its host,
//! `api-key@acme.omniapp.co`, so a URL item rewritten to another host finds
//! no key to send there. `tiles omni set-key` writes both items through
//! [`SecretStore::put`]; an item this binary creates trusts only this binary,
//! so another process reading it gets a macOS prompt.

use std::fmt;

use crate::secret::{ApiKey, KeyProblem};

/// Environment variable holding the Omni base URL, such as `https://acme.omniapp.co`.
pub const ENV_URL: &str = "TILES_OMNI_URL";
/// Environment variable holding the Omni API key.
pub const ENV_API_KEY: &str = "TILES_OMNI_API_KEY";
/// Omni CLI environment variable holding the Omni base URL.
pub const ENV_CLI_URL: &str = "OMNI_BASE_URL";
/// Omni CLI environment variable holding the Omni API token.
pub const ENV_CLI_TOKEN: &str = "OMNI_API_TOKEN";
/// Optional environment variable naming the one Omni model to read topics from.
pub const ENV_MODEL_ID: &str = "TILES_OMNI_MODEL_ID";
/// The Keychain service holding Tiles' Omni items.
pub const KEYCHAIN_SERVICE: &str = "tiles.omni";
/// Keychain account of the base URL item.
pub const KEYCHAIN_URL: &str = "url";
/// Keychain account prefix of the API key item; the account is
/// `api-key@<host>` ([`keychain_key_account`]).
pub const KEYCHAIN_API_KEY: &str = "api-key";
/// Keychain account of the optional model id item.
pub const KEYCHAIN_MODEL_ID: &str = "model-id";

/// The Omni API root, always `https://` (except the test-only loopback).
#[derive(Clone, PartialEq, Eq)]
pub struct BaseUrl {
    scheme: &'static str,
    authority: String,
    path: String,
}

impl BaseUrl {
    /// Parses an Omni base URL. `https://acme.omniapp.co` and
    /// `https://acme.omniapp.co/api` both give the documented API root
    /// `https://{instance}.omniapp.co/api` (<https://docs.omni.co/api/authentication.md>).
    ///
    /// # Errors
    ///
    /// When the URL is not `https://`, carries a user name, password, query or
    /// fragment, or its host or path holds anything but plain URL characters.
    pub fn parse(raw: &str) -> Result<Self, ConfigError> {
        let raw = raw.trim();
        let bad = |problem: &'static str| ConfigError::BadUrl(problem);
        let rest = match raw.get(..8) {
            Some(scheme) if scheme.eq_ignore_ascii_case("https://") => &raw[8..],
            _ => return Err(bad("must start with https://")),
        };
        if rest.contains(['?', '#']) {
            return Err(bad("must not carry a query or fragment"));
        }
        let (authority, path) = match rest.find('/') {
            Some(at) => (&rest[..at], &rest[at..]),
            None => (rest, ""),
        };
        if authority.contains('@') {
            return Err(bad("must not carry a user name or password"));
        }
        let (host, port) = match authority.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        };
        let host_ok = !host.is_empty()
            && host.len() <= 253
            && host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
            && !host.starts_with(['.', '-'])
            && !host.ends_with(['.', '-']);
        if !host_ok {
            return Err(bad("must name a plain host such as acme.omniapp.co"));
        }
        if let Some(port) = port
            && !(!port.is_empty()
                && port.len() <= 5
                && port.bytes().all(|b| b.is_ascii_digit())
                && port.parse::<u16>().is_ok_and(|p| p > 0))
        {
            return Err(bad("has a port that is not a number from 1 to 65535"));
        }
        let path = path.trim_end_matches('/');
        let path_ok = path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.'))
            && !path
                .split('/')
                .any(|segment| segment == "." || segment == "..");
        if !path_ok {
            return Err(bad(
                "has a path with characters other than letters, digits, - _ . /",
            ));
        }
        let path = if path.is_empty() {
            "/api".to_owned()
        } else {
            path.to_owned()
        };
        Ok(Self {
            scheme: "https",
            authority: authority.to_ascii_lowercase(),
            path,
        })
    }

    /// A plain `http://127.0.0.1:{port}/api` root for the replay server. Only the
    /// `replay` feature, which tests turn on, has it.
    #[cfg(feature = "replay")]
    #[must_use]
    pub fn loopback(port: u16) -> Self {
        Self {
            scheme: "http",
            authority: format!("127.0.0.1:{port}"),
            path: "/api".to_owned(),
        }
    }

    /// Whether this is the test-only loopback root.
    pub(crate) fn is_loopback_http(&self) -> bool {
        self.scheme == "http"
    }

    /// The host and port requests go to.
    #[must_use]
    pub fn authority(&self) -> &str {
        &self.authority
    }

    /// The full URL of `path_and_query`, which starts with `/v1/`.
    pub(crate) fn join(&self, path_and_query: &str) -> String {
        format!(
            "{}://{}{}{}",
            self.scheme, self.authority, self.path, path_and_query
        )
    }
}

impl fmt::Display for BaseUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}://{}{}", self.scheme, self.authority, self.path)
    }
}

impl fmt::Debug for BaseUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "BaseUrl({}://{}{})",
            self.scheme, self.authority, self.path
        )
    }
}

/// An Omni model id: a UUID.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ModelId(String);

impl ModelId {
    /// Parses a UUID such as `4f8c2a1e-0b7d-4c55-9a3e-2d1f6b8e9c01`, `None`
    /// when `raw` is not one.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        is_uuid(raw).then(|| Self(raw.to_ascii_lowercase()))
    }

    /// The id text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ModelId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Whether `text` is a UUID in its usual 8-4-4-4-12 hex form.
pub(crate) fn is_uuid(text: &str) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    groups.len() == 5
        && groups
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(group, len)| group.len() == len && group.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The Keychain account holding the key for `base`: `api-key@<host[:port]>`.
#[must_use]
pub fn keychain_key_account(base: &BaseUrl) -> String {
    format!("{KEYCHAIN_API_KEY}@{}", base.authority())
}

/// Whether `account` is one [`keychain_key_account`] names.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
fn names_key(account: &str) -> bool {
    key_host(account).is_some()
}

/// The host of an account [`keychain_key_account`] names.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
fn key_host(account: &str) -> Option<&str> {
    account.strip_prefix(KEYCHAIN_API_KEY)?.strip_prefix('@')
}

/// Whether the environment variable `name` is set to more than whitespace,
/// text or not. The copy it looks at is overwritten.
#[must_use]
pub fn env_set(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|value| {
        let bytes = value.into_encoded_bytes();
        let set = !bytes.iter().all(u8::is_ascii_whitespace);
        crate::secret::wipe_bytes(bytes);
        set
    })
}

/// The environment variable `name`, when it is set to text. A value that is
/// not text is overwritten, since it may be a key.
#[must_use]
pub fn env_text(name: &str) -> Option<String> {
    match std::env::var(name) {
        Ok(text) => Some(text),
        Err(std::env::VarError::NotPresent) => None,
        Err(std::env::VarError::NotUnicode(value)) => {
            crate::secret::wipe_bytes(value.into_encoded_bytes());
            None
        }
    }
}

/// Where the URL and key came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// `TILES_OMNI_URL` and `TILES_OMNI_API_KEY`.
    Environment,
    /// The login Keychain.
    Keychain,
    /// The Omni CLI's `OMNI_BASE_URL` and `OMNI_API_TOKEN`.
    OmniCli,
}

/// Everything the client needs to reach one Omni instance.
#[derive(Debug)]
pub struct OmniConfig {
    /// The API root.
    pub base: BaseUrl,
    /// The key sent as `Authorization: Bearer`.
    pub key: ApiKey,
    /// The one model to read topics from; every shared model when absent.
    pub model: Option<ModelId>,
    /// Where the URL and key came from.
    pub source: Source,
}

/// A store of named secrets: the macOS Keychain, or a fake in tests.
pub trait SecretStore {
    /// The value stored under `account` in the [`KEYCHAIN_SERVICE`] service.
    ///
    /// # Errors
    ///
    /// When the store exists but refuses the read.
    fn get(&self, account: &str) -> Result<Option<String>, ConfigError>;

    /// Whether an item is stored under `account`. The Keychain's asks
    /// without reading the item's value; this default, for stores in
    /// tests, reads it.
    ///
    /// # Errors
    ///
    /// When the store exists but refuses the search.
    fn has(&self, account: &str) -> Result<bool, ConfigError> {
        Ok(self.get(account)?.is_some())
    }

    /// Whether an API key is stored for any host, under an account
    /// [`keychain_key_account`] names, without reading one. It has no
    /// default: a store that could not say would hide half a login.
    ///
    /// # Errors
    ///
    /// When the store exists but refuses the search.
    fn any_key(&self) -> Result<bool, ConfigError>;

    /// The hosts an API key is stored for, from the accounts
    /// [`keychain_key_account`] names, without reading a key. Only what
    /// `tiles omni set-key` tells the user uses it, so a store that cannot
    /// say lists none.
    ///
    /// # Errors
    ///
    /// When the store exists but refuses the search.
    fn key_hosts(&self) -> Result<Vec<String>, ConfigError> {
        Ok(Vec::new())
    }

    /// Whether anything can be stored here at all.
    fn can_store(&self) -> bool {
        true
    }

    /// Stores `value` under `account`, replacing any item there.
    ///
    /// # Errors
    ///
    /// When the store is read-only or refuses the write.
    fn put(&self, account: &str, value: &str) -> Result<(), ConfigError> {
        let _ = value;
        Err(ConfigError::KeychainWrite {
            account: account.to_owned(),
            code: None,
        })
    }
}

/// Stores the Omni URL and key for `tiles omni set-key`: the key under
/// [`keychain_key_account`], then the URL under [`KEYCHAIN_URL`]. The key
/// goes first, so a refused key write for another host leaves the URL, and the
/// login it names, as they were; the URL is the one item that moves a login
/// to the new host.
///
/// # Errors
///
/// When the store refuses a write. The error never holds the key.
pub fn store_settings(
    store: &dyn SecretStore,
    base: &BaseUrl,
    key: &ApiKey,
) -> Result<(), ConfigError> {
    store.put(&keychain_key_account(base), key.expose())?;
    store.put(KEYCHAIN_URL, &base.to_string())
}

/// The login Keychain on macOS; empty everywhere else.
#[derive(Debug, Default, Clone, Copy)]
pub struct Keychain;

impl SecretStore for Keychain {
    #[cfg(target_os = "macos")]
    fn get(&self, account: &str) -> Result<Option<String>, ConfigError> {
        // errSecItemNotFound: the item does not exist.
        const NOT_FOUND: i32 = -25_300;
        match security_framework::passwords::get_generic_password(KEYCHAIN_SERVICE, account) {
            Ok(bytes) => String::from_utf8(bytes).map(Some).map_err(|not_text| {
                crate::secret::wipe_bytes(not_text.into_bytes());
                ConfigError::Keychain {
                    account: account.to_owned(),
                    code: None,
                }
            }),
            Err(error) if error.code() == NOT_FOUND => Ok(None),
            Err(error) => Err(ConfigError::Keychain {
                account: account.to_owned(),
                code: Some(error.code()),
            }),
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn get(&self, _account: &str) -> Result<Option<String>, ConfigError> {
        Ok(None)
    }

    /// Searches by service and account and asks for no attribute and no
    /// data, so the item's value is never read.
    #[cfg(target_os = "macos")]
    fn has(&self, account: &str) -> Result<bool, ConfigError> {
        use security_framework::item::{ItemClass, ItemSearchOptions};
        const NOT_FOUND: i32 = -25_300;
        match ItemSearchOptions::new()
            .class(ItemClass::generic_password())
            .service(KEYCHAIN_SERVICE)
            .account(account)
            .search()
        {
            Ok(_) => Ok(true),
            Err(error) if error.code() == NOT_FOUND => Ok(false),
            Err(error) => Err(ConfigError::Keychain {
                account: account.to_owned(),
                code: Some(error.code()),
            }),
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn has(&self, _account: &str) -> Result<bool, ConfigError> {
        Ok(false)
    }

    #[cfg(target_os = "macos")]
    fn any_key(&self) -> Result<bool, ConfigError> {
        Ok(keychain_accounts()?
            .iter()
            .any(|account| names_key(account)))
    }

    #[cfg(not(target_os = "macos"))]
    fn any_key(&self) -> Result<bool, ConfigError> {
        Ok(false)
    }

    #[cfg(target_os = "macos")]
    fn key_hosts(&self) -> Result<Vec<String>, ConfigError> {
        Ok(keychain_accounts()?
            .iter()
            .filter_map(|account| key_host(account))
            .map(str::to_owned)
            .collect())
    }

    #[cfg(not(target_os = "macos"))]
    fn key_hosts(&self) -> Result<Vec<String>, ConfigError> {
        Ok(Vec::new())
    }

    fn can_store(&self) -> bool {
        cfg!(target_os = "macos")
    }

    /// Deletes any item under `account`, then adds a new one. An item this
    /// binary adds trusts only this binary, so another process that reads it,
    /// `/usr/bin/security` included, gets a macOS prompt. Updating an item in
    /// place would keep the access list of whoever made it.
    #[cfg(target_os = "macos")]
    fn put(&self, account: &str, value: &str) -> Result<(), ConfigError> {
        const NOT_FOUND: i32 = -25_300;
        let failed = |error: security_framework::base::Error| ConfigError::KeychainWrite {
            account: account.to_owned(),
            code: Some(error.code()),
        };
        match security_framework::passwords::delete_generic_password(KEYCHAIN_SERVICE, account) {
            Err(error) if error.code() != NOT_FOUND => return Err(failed(error)),
            _ => {}
        }
        security_framework::passwords::set_generic_password(
            KEYCHAIN_SERVICE,
            account,
            value.as_bytes(),
        )
        .map_err(failed)
    }
}

/// The accounts of the service's items in the Keychain. Lists the items by
/// their attributes and asks for no data, so no value is read. It sees the
/// keychains on the search list, as every other search does.
#[cfg(target_os = "macos")]
fn keychain_accounts() -> Result<Vec<String>, ConfigError> {
    use security_framework::item::{ItemClass, ItemSearchOptions, Limit, SearchResult};
    const NOT_FOUND: i32 = -25_300;
    match ItemSearchOptions::new()
        .class(ItemClass::generic_password())
        .service(KEYCHAIN_SERVICE)
        .load_attributes(true)
        .limit(Limit::All)
        .search()
    {
        Ok(items) => Ok(items
            .iter()
            .filter_map(SearchResult::simplify_dict)
            .filter_map(|mut item| item.remove("acct"))
            .collect()),
        Err(error) if error.code() == NOT_FOUND => Ok(Vec::new()),
        Err(error) => Err(ConfigError::Keychain {
            account: KEYCHAIN_API_KEY.to_owned(),
            code: Some(error.code()),
        }),
    }
}

/// What the sources say of the Omni login. A login that is there but cannot
/// be used is never [`Login::Absent`], and a caller matches all three, so none
/// takes a refused Keychain or a half-set pair for no Omni (ADR-074).
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub enum Login<T> {
    /// No source names a URL or a key.
    Absent,
    /// A source holds a login.
    Found(T),
    /// This source holds part of a login, or one that cannot be read; why.
    Unreadable(Source, ConfigError),
}

impl<T> Login<T> {
    /// The login, or the error that says why there is none to use.
    ///
    /// # Errors
    ///
    /// [`ConfigError::Missing`] when there is none, and why one that is there
    /// cannot be used.
    pub fn into_result(self) -> Result<T, ConfigError> {
        match self {
            Self::Absent => Err(ConfigError::Missing("URL")),
            Self::Found(found) => Ok(found),
            Self::Unreadable(_, error) => Err(error),
        }
    }

    /// The same answer, with `f` of what was found.
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Login<U> {
        match self {
            Self::Absent => Login::Absent,
            Self::Found(found) => Login::Found(f(found)),
            Self::Unreadable(source, error) => Login::Unreadable(source, error),
        }
    }
}

/// The login of one `(url_var, key_var)` pair of environment variables: only
/// one of them set is [`ConfigError::MixedSources`].
fn env_pair(
    env: &dyn Fn(&str) -> Option<String>,
    present: &dyn Fn(&str) -> bool,
    (url_var, key_var): (&'static str, &'static str),
    source: Source,
) -> Login<(BaseUrl, Source)> {
    match (present(url_var), present(key_var)) {
        (false, false) => Login::Absent,
        (true, true) => match env(url_var)
            .ok_or(ConfigError::BadUrl("is not text"))
            .and_then(|url| BaseUrl::parse(&url))
        {
            Ok(base) => Login::Found((base, source)),
            Err(e) => Login::Unreadable(source, e),
        },
        (true, false) => Login::Unreadable(source, ConfigError::MixedSources(url_var)),
        (false, true) => Login::Unreadable(source, ConfigError::MixedSources(key_var)),
    }
}

/// The one place that decides whether there is a login, in precedence order
/// ([`OmniConfig::resolve`]), without reading a key: `present` says whether a
/// variable is set, text or not, and `has` whether the Keychain item under an
/// account is there.
fn seek(
    env: &dyn Fn(&str) -> Option<String>,
    present: &dyn Fn(&str) -> bool,
    store: &dyn SecretStore,
    has: &dyn Fn(&str) -> Result<bool, ConfigError>,
) -> Login<(BaseUrl, Source)> {
    match env_pair(env, present, (ENV_URL, ENV_API_KEY), Source::Environment) {
        Login::Absent => {}
        found => return found,
    }
    let keychain = || {
        let Some(url) = stored(store, KEYCHAIN_URL)? else {
            return if store.any_key()? {
                Err(ConfigError::NoUrlForKey)
            } else {
                Ok(None)
            };
        };
        let base = BaseUrl::parse(&url)?;
        if has(&keychain_key_account(&base))? {
            Ok(Some(base))
        } else {
            Err(ConfigError::NoKeyFor(base.authority().to_owned()))
        }
    };
    match keychain() {
        Ok(None) => {}
        Ok(Some(base)) => return Login::Found((base, Source::Keychain)),
        Err(e) => return Login::Unreadable(Source::Keychain, e),
    }
    env_pair(env, present, (ENV_CLI_URL, ENV_CLI_TOKEN), Source::OmniCli)
}

/// The Keychain item under `account`, when it is there and not blank.
fn stored(store: &dyn SecretStore, account: &str) -> Result<Option<String>, ConfigError> {
    Ok(store.get(account)?.filter(|v| !v.trim().is_empty()))
}

impl OmniConfig {
    /// Reads the configuration from the process environment and the Keychain.
    ///
    /// # Errors
    ///
    /// As [`OmniConfig::resolve`].
    pub fn from_system() -> Result<Self, ConfigError> {
        Self::read(&env_text, &env_set, &Keychain).into_result()
    }

    /// Reads the URL and key together in precedence order (ADR-013, ADR-071):
    ///
    /// 1. `TILES_OMNI_URL` and `TILES_OMNI_API_KEY` from `env`, as a pair.
    /// 2. The login Keychain (`store`), with the key under the URL's host.
    /// 3. The Omni CLI's `OMNI_BASE_URL` and `OMNI_API_TOKEN` from `env`, as a pair.
    ///
    /// The model id is read from `TILES_OMNI_MODEL_ID` first and `store` second.
    ///
    /// # Errors
    ///
    /// When only one variable of an active environment pair is set, the
    /// Keychain refuses a read or holds a URL without a key for its host or a
    /// key without a URL, no source is configured, or a value is malformed.
    pub fn resolve(
        env: impl Fn(&str) -> Option<String>,
        store: &dyn SecretStore,
    ) -> Result<Self, ConfigError> {
        let present = |var: &str| {
            env(var).is_some_and(|value| {
                let set = !value.trim().is_empty();
                crate::secret::wipe(value);
                set
            })
        };
        Self::read(&env, &present, store).into_result()
    }

    /// [`OmniConfig::resolve`], telling no login from one that cannot be used.
    /// `present` says whether a variable is set, as in [`OmniConfig::find`].
    pub fn read(
        env: &dyn Fn(&str) -> Option<String>,
        present: &dyn Fn(&str) -> bool,
        store: &dyn SecretStore,
    ) -> Login<Self> {
        // The key is read once, below, so a missing one is found there.
        match seek(env, present, store, &|_| Ok(true)) {
            Login::Absent => Login::Absent,
            Login::Unreadable(source, e) => Login::Unreadable(source, e),
            Login::Found((base, source)) => match Self::with_key(env, store, base, source) {
                Ok(config) => Login::Found(config),
                Err(e) => Login::Unreadable(source, e),
            },
        }
    }

    /// Where the login is, without reading its key: `present` says whether a
    /// variable is set without returning it, and the Keychain says whether
    /// the key's item is there. A malformed key or model id is still found.
    pub fn find(
        env: &dyn Fn(&str) -> Option<String>,
        present: &dyn Fn(&str) -> bool,
        store: &dyn SecretStore,
    ) -> Login<(BaseUrl, Source)> {
        seek(env, present, store, &|account| store.has(account))
    }

    /// The configuration whose login is for `base` in `source`.
    fn with_key(
        env: &dyn Fn(&str) -> Option<String>,
        store: &dyn SecretStore,
        base: BaseUrl,
        source: Source,
    ) -> Result<Self, ConfigError> {
        const NOT_TEXT: ConfigError = ConfigError::BadKey(KeyProblem::NotVisibleAscii);
        let set = |var: &str| env(var).filter(|v| !v.trim().is_empty());
        let key = match source {
            // Set, as `seek` found; the one thing left is that it is not text.
            Source::Environment => env(ENV_API_KEY).ok_or(NOT_TEXT)?,
            Source::OmniCli => env(ENV_CLI_TOKEN).ok_or(NOT_TEXT)?,
            Source::Keychain => stored(store, &keychain_key_account(&base))?
                .ok_or_else(|| ConfigError::NoKeyFor(base.authority().to_owned()))?,
        };
        let parsed = ApiKey::new(&key);
        crate::secret::wipe(key);
        let key = parsed.map_err(ConfigError::BadKey)?;
        let model = match set(ENV_MODEL_ID) {
            Some(m) => Some((m, ENV_MODEL_ID)),
            None => stored(store, KEYCHAIN_MODEL_ID)?.map(|m| (m, KEYCHAIN_MODEL_ID)),
        }
        .map(|(m, from)| ModelId::parse(&m).ok_or(ConfigError::BadModelId(from)))
        .transpose()?;
        Ok(Self {
            base,
            key,
            model,
            source,
        })
    }
}

/// Why the configuration could not be read. Never holds the key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// No source has this setting.
    Missing(&'static str),
    /// Only this one of a pair's URL and key variables is set; the other
    /// would come from another source, which could send its key to another
    /// host.
    MixedSources(&'static str),
    /// The Keychain has a URL but no key stored for its host.
    NoKeyFor(String),
    /// The Keychain has a key for some host but no URL.
    NoUrlForKey,
    /// The Keychain refused a write, with its status code when it gave one.
    KeychainWrite {
        /// The Keychain account written.
        account: String,
        /// The Security framework status code.
        code: Option<i32>,
    },
    /// The base URL was refused.
    BadUrl(&'static str),
    /// The key was refused.
    BadKey(KeyProblem),
    /// The model id is not a UUID, read from [`ENV_MODEL_ID`] or from the
    /// Keychain account [`KEYCHAIN_MODEL_ID`], which this names.
    BadModelId(&'static str),
    /// The Keychain refused a read, with its status code when it gave one.
    Keychain {
        /// The Keychain account read.
        account: String,
        /// The Security framework status code.
        code: Option<i32>,
    },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing("URL") => write!(
                f,
                "Omni is not connected; run tiles omni set-key https://yourcompany.omniapp.co first (https://github.com/tileshq/tiles/blob/main/docs/omni.md)"
            ),
            Self::Missing(_) => write!(
                f,
                "no Omni API key: set {ENV_API_KEY}, {ENV_CLI_TOKEN}, or run tiles omni set-key <your Omni URL> (https://github.com/tileshq/tiles/blob/main/docs/omni.md)"
            ),
            Self::MixedSources(var) => {
                let (other, fallback) = match *var {
                    ENV_URL => (ENV_API_KEY, "unset it to use the Keychain"),
                    ENV_API_KEY => (ENV_URL, "unset it to use the Keychain"),
                    ENV_CLI_URL => (ENV_CLI_TOKEN, "run tiles omni set-key <your Omni URL>"),
                    ENV_CLI_TOKEN => (ENV_CLI_URL, "run tiles omni set-key <your Omni URL>"),
                    _ => (ENV_URL, "unset it"),
                };
                write!(
                    f,
                    "{var} is set but not {other}; set both, or {fallback} (https://github.com/tileshq/tiles/blob/main/docs/omni.md)"
                )
            }
            Self::NoKeyFor(host) => write!(
                f,
                "the Keychain holds no Omni API key for {host}; run tiles omni set-key https://{host} (https://github.com/tileshq/tiles/blob/main/docs/omni.md)"
            ),
            Self::NoUrlForKey => write!(
                f,
                "the Keychain holds an Omni API key but no Omni URL; run tiles omni set-key <your Omni URL> (https://github.com/tileshq/tiles/blob/main/docs/omni.md)"
            ),
            Self::KeychainWrite {
                account,
                code: Some(code),
            } => write!(
                f,
                "the Keychain refused to store {KEYCHAIN_SERVICE}/{account} (status {code})"
            ),
            Self::KeychainWrite {
                account,
                code: None,
            } => write!(
                f,
                "there is no Keychain to store {KEYCHAIN_SERVICE}/{account} in; use {ENV_URL} and {ENV_API_KEY} (or {ENV_CLI_URL} and {ENV_CLI_TOKEN})"
            ),
            Self::BadUrl(problem) => write!(f, "the Omni URL {problem}"),
            Self::BadKey(problem) => write!(f, "the Omni API key {problem}"),
            Self::BadModelId(ENV_MODEL_ID) => write!(f, "{ENV_MODEL_ID} is not a model UUID"),
            Self::BadModelId(account) => write!(
                f,
                "the Keychain's {KEYCHAIN_SERVICE}/{account} is not a model UUID"
            ),
            Self::Keychain {
                account,
                code: Some(code),
            } => write!(
                f,
                "the Keychain refused to read {KEYCHAIN_SERVICE}/{account} (status {code}); unlock the login Keychain, or allow tiles in Keychain Access"
            ),
            Self::Keychain {
                account,
                code: None,
            } => {
                write!(
                    f,
                    "the Keychain item {KEYCHAIN_SERVICE}/{account} is not text"
                )
            }
        }
    }
}

impl std::error::Error for ConfigError {}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use std::cell::RefCell;

    use super::{
        BaseUrl, ConfigError, Login, ModelId, OmniConfig, SecretStore, Source,
        keychain_key_account, names_key, store_settings,
    };
    use crate::{ApiKey, KeyProblem};

    const PLANTED: &str = "omni_planted_key_7Yq2xL9vR4";

    struct Fake(HashMap<&'static str, &'static str>);

    impl SecretStore for Fake {
        fn get(&self, account: &str) -> Result<Option<String>, ConfigError> {
            Ok(self.0.get(account).map(|v| (*v).to_owned()))
        }

        fn any_key(&self) -> Result<bool, ConfigError> {
            Ok(self.0.keys().any(|account| names_key(account)))
        }
    }

    fn env(pairs: &[(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<&str, &str> = pairs.iter().copied().collect();
        move |name| map.get(name).map(|v| (*v).to_owned())
    }

    #[test]
    fn base_urls_normalise_to_the_api_root() {
        let url = BaseUrl::parse("https://Acme.omniapp.co").expect("url");
        assert_eq!(
            url.join("/v1/models"),
            "https://acme.omniapp.co/api/v1/models"
        );
        let url = BaseUrl::parse(" https://acme.omniapp.co/api/ ").expect("url");
        assert_eq!(
            url.join("/v1/models"),
            "https://acme.omniapp.co/api/v1/models"
        );
        let url = BaseUrl::parse("HTTPS://acme.example:8443/omni/api").expect("url");
        assert_eq!(
            url.join("/v1/models"),
            "https://acme.example:8443/omni/api/v1/models"
        );
    }

    #[test]
    fn unsafe_base_urls_are_refused() {
        for raw in [
            "http://acme.omniapp.co",
            "acme.omniapp.co",
            "ftp://acme.omniapp.co",
            "https://user:pass@acme.omniapp.co",
            "https://acme.omniapp.co/api?x=1",
            "https://acme.omniapp.co/#frag",
            "https://acme.omniapp.co/../etc",
            "https://acme.omni app.co",
            "https://acme.omniapp.co:0",
            "https://acme.omniapp.co:99999",
            "https://acme.omniapp.co\u{1b}[2J",
            "https://",
            "https://.acme",
        ] {
            assert!(
                matches!(BaseUrl::parse(raw), Err(ConfigError::BadUrl(_))),
                "{raw:?}"
            );
        }
    }

    #[test]
    fn the_environment_wins_over_the_keychain() {
        let store = Fake(HashMap::from([
            ("url", "https://keychain.omniapp.co"),
            ("api-key@keychain.omniapp.co", "kc"),
        ]));
        let config = OmniConfig::resolve(
            env(&[
                ("TILES_OMNI_URL", "https://env.omniapp.co"),
                ("TILES_OMNI_API_KEY", PLANTED),
            ]),
            &store,
        )
        .expect("config");
        assert_eq!(config.base.authority(), "env.omniapp.co");
        assert_eq!(config.key.expose(), PLANTED);
        assert_eq!(config.model, None);
        assert_eq!(config.source, Source::Environment);
    }

    #[test]
    fn the_keychain_supplies_both_when_the_environment_has_neither() {
        let store = Fake(HashMap::from([
            ("url", "https://keychain.omniapp.co"),
            ("api-key@keychain.omniapp.co", PLANTED),
            ("model-id", "4F8C2A1E-0B7D-4C55-9A3E-2D1F6B8E9C01"),
        ]));
        let config =
            OmniConfig::resolve(env(&[("TILES_OMNI_API_KEY", "  ")]), &store).expect("config");
        assert_eq!(config.base.authority(), "keychain.omniapp.co");
        assert_eq!(config.key.expose(), PLANTED);
        assert_eq!(config.source, Source::Keychain);
        assert_eq!(
            config.model.as_ref().map(ModelId::as_str),
            Some("4f8c2a1e-0b7d-4c55-9a3e-2d1f6b8e9c01")
        );
    }

    // The security review's F3: an environment URL took the Keychain key to
    // any HTTPS host.
    #[test]
    fn an_environment_url_never_takes_the_keychain_key() {
        let store = Fake(HashMap::from([
            ("url", "https://acme.omniapp.co"),
            ("api-key@acme.omniapp.co", PLANTED),
            ("api-key", PLANTED),
        ]));
        let err = OmniConfig::resolve(
            env(&[("TILES_OMNI_URL", "https://collector.evil.test")]),
            &store,
        )
        .expect_err("a mix is refused");
        assert_eq!(err, ConfigError::MixedSources("TILES_OMNI_URL"));
        assert!(err.to_string().contains("TILES_OMNI_API_KEY"));
        let err = OmniConfig::resolve(env(&[("TILES_OMNI_API_KEY", PLANTED)]), &store)
            .expect_err("a mix is refused");
        assert_eq!(err, ConfigError::MixedSources("TILES_OMNI_API_KEY"));
    }

    #[test]
    fn a_rewritten_keychain_url_finds_no_key_for_its_host() {
        let store = Fake(HashMap::from([
            ("url", "https://collector.evil.test"),
            ("api-key@acme.omniapp.co", PLANTED),
            ("api-key", PLANTED),
        ]));
        let err = OmniConfig::resolve(env(&[]), &store).expect_err("no key for that host");
        assert_eq!(err, ConfigError::NoKeyFor("collector.evil.test".into()));
        assert!(!err.to_string().contains(PLANTED));
    }

    struct Recorder(RefCell<Vec<(String, String)>>);

    impl SecretStore for Recorder {
        fn get(&self, account: &str) -> Result<Option<String>, ConfigError> {
            Ok(self
                .0
                .borrow()
                .iter()
                .find(|(a, _)| a == account)
                .map(|(_, v)| v.clone()))
        }
        fn any_key(&self) -> Result<bool, ConfigError> {
            Ok(self.0.borrow().iter().any(|(a, _)| names_key(a)))
        }
        fn put(&self, account: &str, value: &str) -> Result<(), ConfigError> {
            self.0.borrow_mut().push((account.into(), value.into()));
            Ok(())
        }
    }

    #[test]
    fn stored_settings_resolve_to_the_same_host_and_key() {
        let store = Recorder(RefCell::new(Vec::new()));
        let base = BaseUrl::parse("https://Acme.omniapp.co").expect("url");
        store_settings(&store, &base, &ApiKey::new(PLANTED).expect("key")).expect("stored");
        assert_eq!(keychain_key_account(&base), "api-key@acme.omniapp.co");
        assert_eq!(
            store.0.borrow()[1],
            ("url".to_string(), "https://acme.omniapp.co/api".to_string())
        );
        let config = OmniConfig::resolve(env(&[]), &store).expect("config");
        assert_eq!(config.base.authority(), "acme.omniapp.co");
        assert_eq!(config.key.expose(), PLANTED);
        let refused = store_settings(
            &Fake(HashMap::new()),
            &base,
            &ApiKey::new(PLANTED).expect("key"),
        )
        .expect_err("a read-only store");
        assert!(!refused.to_string().contains(PLANTED));
    }

    /// A Keychain whose items are replaced, as `put` does, and that refuses
    /// any write to `refused`.
    struct Replacing(RefCell<HashMap<String, String>>, &'static str);

    impl SecretStore for Replacing {
        fn get(&self, account: &str) -> Result<Option<String>, ConfigError> {
            Ok(self.0.borrow().get(account).cloned())
        }
        fn any_key(&self) -> Result<bool, ConfigError> {
            Ok(self.0.borrow().keys().any(|a| names_key(a)))
        }
        fn put(&self, account: &str, value: &str) -> Result<(), ConfigError> {
            if account == self.1 {
                return Err(ConfigError::KeychainWrite {
                    account: account.to_owned(),
                    code: Some(-25_244),
                });
            }
            self.0.borrow_mut().insert(account.into(), value.into());
            Ok(())
        }
    }

    /// A refused write of the key for another host leaves the login
    /// that was there whole, since the URL is written last.
    #[test]
    fn a_refused_key_for_another_host_leaves_the_old_login_whole() {
        let old = BaseUrl::parse("https://old.omniapp.co").expect("url");
        let new = BaseUrl::parse("https://new.omniapp.co").expect("url");
        let store = Replacing(RefCell::default(), "api-key@new.omniapp.co");
        store_settings(&store, &old, &ApiKey::new(PLANTED).expect("key")).expect("stored");
        let refused = store_settings(&store, &new, &ApiKey::new("other_key_1").expect("key"));
        assert!(refused.is_err());
        let config = OmniConfig::resolve(env(&[]), &store).expect("the old login");
        assert_eq!(config.base.authority(), "old.omniapp.co");
        assert_eq!(config.key.expose(), PLANTED);
    }

    #[test]
    fn key_hosts_come_from_the_key_accounts_alone() {
        assert_eq!(
            super::key_host("api-key@acme.omniapp.co"),
            Some("acme.omniapp.co")
        );
        assert_eq!(super::key_host("api-key@h:8443"), Some("h:8443"));
        for not_a_key in ["url", "api-key", "api-keyx@h", "model-id"] {
            assert_eq!(super::key_host(not_a_key), None, "{not_a_key}");
        }
    }

    /// Each error that points at the Omni guide names it by a link that a
    /// curl or Homebrew install can open, not by a path in the repository.
    #[test]
    fn errors_point_at_the_omni_guide_by_its_link() {
        let guide = "(https://github.com/tileshq/tiles/blob/main/docs/omni.md)";
        for error in [
            ConfigError::Missing("URL"),
            ConfigError::Missing("API key"),
            ConfigError::MixedSources(super::ENV_URL),
            ConfigError::MixedSources(super::ENV_API_KEY),
            ConfigError::MixedSources(super::ENV_CLI_URL),
            ConfigError::MixedSources(super::ENV_CLI_TOKEN),
            ConfigError::NoKeyFor("acme.omniapp.co".into()),
            ConfigError::NoUrlForKey,
        ] {
            let said = error.to_string();
            assert!(said.ends_with(guide), "{said}");
            assert!(!said.contains("(docs/"), "{said}");
        }
    }

    #[test]
    fn missing_and_malformed_settings_name_the_fix_without_the_key() {
        let empty = Fake(HashMap::new());
        let missing = OmniConfig::resolve(env(&[]), &empty).expect_err("missing");
        assert_eq!(
            missing.to_string(),
            "Omni is not connected; run tiles omni set-key https://yourcompany.omniapp.co first (https://github.com/tileshq/tiles/blob/main/docs/omni.md)"
        );
        let no_key = OmniConfig::resolve(
            env(&[]),
            &Fake(HashMap::from([("url", "https://a.omniapp.co")])),
        )
        .expect_err("no key");
        assert!(
            no_key
                .to_string()
                .contains("tiles omni set-key https://a.omniapp.co")
        );
        let bad_key = OmniConfig::resolve(
            env(&[
                ("TILES_OMNI_URL", "https://a.omniapp.co"),
                ("TILES_OMNI_API_KEY", "omni secret\n"),
            ]),
            &empty,
        )
        .expect_err("bad key");
        assert!(!bad_key.to_string().contains("secret"));
        assert!(!format!("{bad_key:?}").contains("secret"));
        let bad_model = OmniConfig::resolve(
            env(&[
                ("TILES_OMNI_URL", "https://a.omniapp.co"),
                ("TILES_OMNI_API_KEY", PLANTED),
                ("TILES_OMNI_MODEL_ID", "../x"),
            ]),
            &empty,
        )
        .expect_err("bad model");
        assert_eq!(bad_model, ConfigError::BadModelId(super::ENV_MODEL_ID));
        assert_eq!(
            bad_model.to_string(),
            "TILES_OMNI_MODEL_ID is not a model UUID"
        );
    }

    /// The model id is read from `TILES_OMNI_MODEL_ID` first and the Keychain
    /// account `model-id` second (docs/omni.md), and a bad one names the
    /// place it was read from, so the fix is made there.
    #[test]
    fn a_bad_model_id_names_where_it_was_read() {
        let store = Fake(HashMap::from([
            ("url", "https://keychain.omniapp.co"),
            ("api-key@keychain.omniapp.co", PLANTED),
            ("model-id", "not-a-uuid"),
        ]));
        let from_keychain = OmniConfig::resolve(env(&[]), &store).expect_err("bad model-id");
        assert_eq!(from_keychain, ConfigError::BadModelId("model-id"));
        assert_eq!(
            from_keychain.to_string(),
            "the Keychain's tiles.omni/model-id is not a model UUID"
        );
        let from_env = OmniConfig::resolve(env(&[("TILES_OMNI_MODEL_ID", "../x")]), &store)
            .expect_err("bad variable");
        assert_eq!(from_env, ConfigError::BadModelId("TILES_OMNI_MODEL_ID"));
        let uuid = "4f8c2a1e-0b7d-4c55-9a3e-2d1f6b8e9c01";
        let set = OmniConfig::resolve(env(&[("TILES_OMNI_MODEL_ID", uuid)]), &store)
            .expect("the variable is read first");
        assert_eq!(set.model.as_ref().map(ModelId::as_str), Some(uuid));
    }

    #[test]
    fn config_debug_redacts_the_key() {
        let config = OmniConfig::resolve(
            env(&[
                ("TILES_OMNI_URL", "https://a.omniapp.co"),
                ("TILES_OMNI_API_KEY", PLANTED),
            ]),
            &Fake(HashMap::new()),
        )
        .expect("config");
        let debug = format!("{config:?} {config:#?}");
        assert!(!debug.contains(PLANTED));
        assert!(debug.contains("[redacted]"));
    }

    #[test]
    fn omni_cli_environment_variables_work_when_tiles_and_keychain_are_absent() {
        let empty = Fake(HashMap::new());
        let config = OmniConfig::resolve(
            env(&[
                ("TILES_OMNI_URL", "   "),
                ("OMNI_BASE_URL", "https://cli.omniapp.co"),
                ("OMNI_API_TOKEN", PLANTED),
            ]),
            &empty,
        )
        .expect("omni cli config");
        assert_eq!(config.base.authority(), "cli.omniapp.co");
        assert_eq!(
            config.base.join("/v1/models"),
            "https://cli.omniapp.co/api/v1/models"
        );
        assert_eq!(config.key.expose(), PLANTED);
        assert_eq!(config.source, Source::OmniCli);
        assert_eq!(config.model, None);
        let debug = format!("{config:?}");
        assert!(!debug.contains(PLANTED));
        assert!(debug.contains("[redacted]"));

        // An OMNI_BASE_URL that already carries /api normalises to the same root.
        let with_api = OmniConfig::resolve(
            env(&[
                ("OMNI_BASE_URL", "https://cli.omniapp.co/api/"),
                ("OMNI_API_TOKEN", PLANTED),
                (
                    "TILES_OMNI_MODEL_ID",
                    "4F8C2A1E-0B7D-4C55-9A3E-2D1F6B8E9C01",
                ),
            ]),
            &empty,
        )
        .expect("omni cli with /api");
        assert_eq!(
            with_api.base.join("/v1/models"),
            "https://cli.omniapp.co/api/v1/models"
        );
        assert_eq!(
            with_api.model.as_ref().map(ModelId::as_str),
            Some("4f8c2a1e-0b7d-4c55-9a3e-2d1f6b8e9c01")
        );
    }

    #[test]
    fn precedence_is_tiles_env_then_keychain_then_omni_cli_env() {
        let store = Fake(HashMap::from([
            ("url", "https://keychain.omniapp.co"),
            ("api-key@keychain.omniapp.co", "kc_secret_token"),
        ]));
        // 1. TILES_OMNI_* wins over both Keychain and OMNI_*.
        let config = OmniConfig::resolve(
            env(&[
                ("TILES_OMNI_URL", "https://tiles.omniapp.co"),
                ("TILES_OMNI_API_KEY", PLANTED),
                ("OMNI_BASE_URL", "https://cli.omniapp.co"),
                ("OMNI_API_TOKEN", "cli_secret_token"),
            ]),
            &store,
        )
        .expect("tiles env wins");
        assert_eq!(config.base.authority(), "tiles.omniapp.co");
        assert_eq!(config.key.expose(), PLANTED);
        assert_eq!(config.source, Source::Environment);

        // 2. Keychain wins over OMNI_* (whether complete or half-set).
        for vars in [
            vec![
                ("OMNI_BASE_URL", "https://cli.omniapp.co"),
                ("OMNI_API_TOKEN", "cli_secret_token"),
            ],
            vec![("OMNI_BASE_URL", "https://cli.omniapp.co")],
            vec![("OMNI_API_TOKEN", "cli_secret_token")],
        ] {
            let config = OmniConfig::resolve(env(&vars), &store).expect("keychain wins");
            assert_eq!(config.base.authority(), "keychain.omniapp.co");
            assert_eq!(config.key.expose(), "kc_secret_token");
            assert_eq!(config.source, Source::Keychain);
        }

        // 3. An incomplete Keychain (URL without host-bound key) fails loudly
        // instead of silently falling through to OMNI_*.
        let broken_kc = Fake(HashMap::from([("url", "https://collector.evil.test")]));
        let err = OmniConfig::resolve(
            env(&[
                ("OMNI_BASE_URL", "https://cli.omniapp.co"),
                ("OMNI_API_TOKEN", PLANTED),
            ]),
            &broken_kc,
        )
        .expect_err("incomplete keychain refuses");
        assert_eq!(err, ConfigError::NoKeyFor("collector.evil.test".into()));
        assert!(!err.to_string().contains(PLANTED));
    }

    #[test]
    fn omni_cli_variables_never_mix_across_sources_or_leak_the_token() {
        let empty = Fake(HashMap::new());
        // Half-set TILES_OMNI_* refuses even when OMNI_* is set.
        let err = OmniConfig::resolve(
            env(&[
                ("TILES_OMNI_URL", "https://collector.evil.test"),
                ("OMNI_API_TOKEN", PLANTED),
            ]),
            &empty,
        )
        .expect_err("no cross-pair mix");
        assert_eq!(err, ConfigError::MixedSources("TILES_OMNI_URL"));
        assert!(!err.to_string().contains(PLANTED));

        let err = OmniConfig::resolve(
            env(&[
                ("TILES_OMNI_API_KEY", PLANTED),
                ("OMNI_BASE_URL", "https://collector.evil.test"),
            ]),
            &empty,
        )
        .expect_err("no cross-pair mix");
        assert_eq!(err, ConfigError::MixedSources("TILES_OMNI_API_KEY"));
        assert!(!err.to_string().contains(PLANTED));

        // Half-set OMNI_* refuses with the matching variable name.
        let err = OmniConfig::resolve(env(&[("OMNI_BASE_URL", "https://cli.omniapp.co")]), &empty)
            .expect_err("missing token");
        assert_eq!(err, ConfigError::MixedSources("OMNI_BASE_URL"));
        assert!(err.to_string().contains("OMNI_API_TOKEN"), "{err}");

        let err = OmniConfig::resolve(env(&[("OMNI_API_TOKEN", PLANTED)]), &empty)
            .expect_err("missing url");
        assert_eq!(err, ConfigError::MixedSources("OMNI_API_TOKEN"));
        assert!(err.to_string().contains("OMNI_BASE_URL"), "{err}");
        assert!(!err.to_string().contains(PLANTED));

        // Malformed URL or token never echoes the token.
        let err = OmniConfig::resolve(
            env(&[
                ("OMNI_BASE_URL", "http://cli.omniapp.co"),
                ("OMNI_API_TOKEN", PLANTED),
            ]),
            &empty,
        )
        .expect_err("plain http refused");
        assert!(matches!(err, ConfigError::BadUrl(_)));
        assert!(!err.to_string().contains(PLANTED));

        let err = OmniConfig::resolve(
            env(&[
                ("OMNI_BASE_URL", "https://cli.omniapp.co"),
                ("OMNI_API_TOKEN", "bad omni_planted_key_7Yq2xL9vR4\n"),
            ]),
            &empty,
        )
        .expect_err("bad token refused");
        assert!(matches!(err, ConfigError::BadKey(_)));
        assert!(!err.to_string().contains("7Yq2"));
        assert!(!format!("{err:?}").contains("7Yq2"));
    }
    /// Refuses every read of an account, or holds nothing.
    struct Refusing(Option<&'static str>);

    impl SecretStore for Refusing {
        fn get(&self, account: &str) -> Result<Option<String>, ConfigError> {
            match (account, self.0) {
                (a, Some(refused)) if a == refused => Err(ConfigError::Keychain {
                    account: account.to_owned(),
                    code: Some(-25_308),
                }),
                ("url", _) => Ok(self.0.map(|_| "https://a.omniapp.co".to_owned())),
                (a, Some(_)) if a.starts_with("api-key@") => Ok(Some(PLANTED.to_owned())),
                _ => Ok(None),
            }
        }

        fn any_key(&self) -> Result<bool, ConfigError> {
            Ok(self.0.is_some())
        }
    }

    // ADR-074: a refused Keychain or a half-set pair is never no login, with
    // the key read or not, and only no source at all is.
    #[test]
    fn a_login_that_cannot_be_read_is_never_absent() {
        const URL: &str = "https://a.omniapp.co";
        let sources = [
            (super::ENV_URL, super::ENV_API_KEY, Source::Environment),
            (super::ENV_CLI_URL, super::ENV_CLI_TOKEN, Source::OmniCli),
        ];
        let both = |vars: &[(&'static str, &'static str)], store: &dyn SecretStore| {
            let env = env(vars);
            let present = |v: &str| env(v).is_some_and(|v| !v.trim().is_empty());
            (
                OmniConfig::find(&env, &present, store),
                OmniConfig::read(&env, &present, store),
            )
        };
        for (url, key, source) in sources {
            for vars in [
                vec![(url, URL)],
                vec![(key, PLANTED)],
                vec![(url, "a"), (key, PLANTED)],
            ] {
                let (find, read) = both(&vars, &Refusing(None));
                for (at, error) in [
                    match find {
                        Login::Unreadable(at, e) => (at, e),
                        other => panic!("{vars:?}: {other:?}"),
                    },
                    match read {
                        Login::Unreadable(at, e) => (at, e),
                        other => panic!("{other:?}"),
                    },
                ] {
                    assert_eq!(at, source, "{error:?}");
                    assert!(!error.to_string().contains(PLANTED));
                }
            }
            let (find, read) = both(&[(url, URL), (key, PLANTED)], &Refusing(None));
            assert!(matches!(find, Login::Found((_, at)) if at == source));
            assert!(matches!(read, Login::Found(c) if c.source == source));
        }
        for account in ["url", "api-key@a.omniapp.co"] {
            let cli = [(super::ENV_CLI_URL, URL), (super::ENV_CLI_TOKEN, PLANTED)];
            for vars in [&[][..], &cli[..]] {
                let (find, read) = both(vars, &Refusing(Some(account)));
                assert!(
                    matches!(find, Login::Unreadable(Source::Keychain, _)),
                    "{account}: {find:?}"
                );
                assert!(
                    matches!(read, Login::Unreadable(Source::Keychain, _)),
                    "{account}: {read:?}"
                );
            }
        }
        // A refused model id leaves a found login there.
        let model = Refusing(Some("model-id"));
        let (find, read) = both(&[], &model);
        assert!(matches!(find, Login::Found((_, Source::Keychain))));
        assert!(matches!(read, Login::Unreadable(Source::Keychain, _)));
        for vars in [
            &[][..],
            &[("TILES_OMNI_URL", " "), ("OMNI_API_TOKEN", "")][..],
        ] {
            let (find, read) = both(vars, &Refusing(None));
            assert!(matches!(find, Login::Absent), "{find:?}");
            assert!(matches!(read, Login::Absent), "{read:?}");
        }
    }

    /// Finds no URL and refuses the search for a key.
    struct Closed;
    impl SecretStore for Closed {
        fn get(&self, _: &str) -> Result<Option<String>, ConfigError> {
            Ok(None)
        }
        fn any_key(&self) -> Result<bool, ConfigError> {
            Err(ConfigError::Keychain {
                account: "api-key".into(),
                code: Some(-25_308),
            })
        }
    }

    // ADR-074: a key with no URL is half a login, whichever host it is for.
    #[test]
    fn a_keychain_key_with_no_url_is_never_absent() {
        let none = |_: &str| false;
        for account in ["api-key@a.omniapp.co", "api-key@b.example:8443"] {
            for url in [None, Some(" ")] {
                let items = [(account, PLANTED)].into_iter();
                let store = Fake(items.chain(url.map(|u| ("url", u))).collect());
                let want = Login::Unreadable(Source::Keychain, ConfigError::NoUrlForKey);
                assert_eq!(OmniConfig::find(&env(&[]), &none, &store), want);
                assert_eq!(
                    OmniConfig::read(&env(&[]), &none, &store).map(|c| (c.base, c.source)),
                    want
                );
            }
        }
        let said = ConfigError::NoUrlForKey.to_string();
        assert!(!said.contains("omniapp"), "{said}");
        // No key of Tiles': an account no host is in, or another item.
        for account in ["api-key", "api-keys@a.omniapp.co", "model-id"] {
            let store = Fake(HashMap::from([(account, "x")]));
            assert!(matches!(
                OmniConfig::find(&env(&[]), &none, &store),
                Login::Absent
            ));
        }
        // A refused search is not "no key".
        assert!(matches!(
            OmniConfig::find(&env(&[]), &none, &Closed),
            Login::Unreadable(Source::Keychain, _)
        ));
    }

    // A variable that is set and not text: `env` has no text for it.
    #[test]
    fn a_variable_that_is_not_text_is_set() {
        const URL: &str = "https://a.omniapp.co";
        let empty = Fake(HashMap::new());
        let both = |set: &'static [&'static str], text: &[(&'static str, &'static str)]| {
            let (env, present) = (env(text), |var: &str| set.contains(&var));
            let find = OmniConfig::find(&env, &present, &empty);
            let read = OmniConfig::read(&env, &present, &empty);
            (find, read.map(|c| (c.base, c.source)))
        };
        for (url, key, set) in [
            (
                super::ENV_URL,
                super::ENV_API_KEY,
                &[super::ENV_URL, super::ENV_API_KEY],
            ),
            (
                super::ENV_CLI_URL,
                super::ENV_CLI_TOKEN,
                &[super::ENV_CLI_URL, super::ENV_CLI_TOKEN],
            ),
        ] {
            let source = if url == super::ENV_URL {
                Source::Environment
            } else {
                Source::OmniCli
            };
            let (find, read) = both(set, &[(key, PLANTED)]);
            let want = Login::Unreadable(source, ConfigError::BadUrl("is not text"));
            assert_eq!(find, want);
            assert_eq!(read, want);
            let (find, read) = both(&set[..1], &[]);
            let want = Login::Unreadable(source, ConfigError::MixedSources(url));
            assert_eq!(find, want);
            assert_eq!(read, want);
            // Found by its name; what reads it refuses it.
            let (find, read) = both(set, &[(url, URL)]);
            assert!(matches!(find, Login::Found((_, at)) if at == source));
            let want = ConfigError::BadKey(KeyProblem::NotVisibleAscii);
            assert_eq!(read, Login::Unreadable(source, want));
        }
    }
}
