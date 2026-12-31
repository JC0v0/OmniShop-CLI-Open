//! Browser sessions are separate from verified business grants.
//! Only explicit single-binding, no-sync Douyin reads use the Compass session probe.
// Embed entry scripts at compile time, resolving their imports from the same package at runtime.
macro_rules! worker {
    ($platform:literal, $file:literal) => {
        ($platform, include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/packages/", $platform, "/", $file)))
    };
}
mod cipher;
mod lifecycle;
mod accounts;
mod onboarding;
mod wdt_account;
mod console;
mod compass;
mod pdd;
mod kuaishou;
mod kuaishou_session;
mod douyin;
#[cfg_attr(unix, path = "auth/unix_vault.rs")]
mod user_vault;
mod official;
#[cfg(test)]
mod tests;
#[cfg_attr(windows, path = "auth/windows.rs")]
#[cfg_attr(unix, path = "auth/unix.rs")]
mod storage;
use crate::args::{Cli, CredCommand};
use crate::{
    args::{AuthCommand, Command, StockinCommand},
    model::Platform,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use storage::regular;
use zeroize::{Zeroize, Zeroizing};

pub fn execute(cli: &Cli) -> Result<Value> {
    let key = cli.binding.as_deref();
    if key.is_some_and(|k| !valid_key(k)) {
        return Err(MISSING);
    }
    if let Command::Account(command) = &cli.command {
        if cli.unlock{return Err("invalid_arguments")}
        return onboarding::run(command,key,cli.quiet)
    }
    if let Command::Kuaishou(command) = &cli.command {
        if cli.unlock { return Err("invalid_arguments"); }
        return kuaishou::execute(command,key);
    }
    if let Command::Pdd(command) = &cli.command {
        if cli.unlock { return Err("invalid_arguments"); }
        return pdd::execute(command,key);
    }
    if let Command::Wdt(command) = &cli.command {
        if cli.unlock { return Err("invalid_arguments"); }
        return wdt_account::execute(command,key);
    }
    if let Command::Login { platform: Platform::Wangdiantong, open_official:true, login_timeout, shop:None,
        browser:None, profile_dir:None, save_login:false, client_input:false, no_save_login:false, .. } = &cli.command {
        if cli.unlock {return Err("invalid_arguments")}
        return wdt_account::login(key,*login_timeout,None);
    }
    if let Command::Login { platform: Platform::Kuaishou, open_official: true, shop,
        browser, profile_dir, save_login, client_input, login_timeout, no_save_login, .. } = &cli.command {
        if key.is_some() || shop.is_some() || browser.is_some() || profile_dir.is_some() {
            return Err("invalid_arguments");
        }
        if *client_input {
            if !cli.windows_user || *no_save_login { return Err("invalid_arguments"); }
            return kuaishou::login(shop.as_deref(), true, *login_timeout, None);
        }
        return official::open_kuaishou(*save_login);
    }
    if let Command::Login {platform:Platform::Pinduoduo,shop,browser,profile_dir,save_login,no_save_login,
        open_official:true,client_input,login_timeout,..} = &cli.command {
        if key.is_some() || cli.unlock || browser.is_some() || profile_dir.is_some() || *save_login
            || *no_save_login || *client_input && (!cli.windows_user || shop.is_some()) {
            return Err("invalid_arguments");
        }
        return pdd::login(shop.as_deref(),*client_input,*login_timeout,None);
    }
    if let Command::Feige(command) = &cli.command {
        if cli.unlock {return Err("invalid_arguments")}
        return match command {
            crate::args::FeigeCommand::Report(report) => compass::execute_feige(report, key),
            _ => compass::execute_chat(command, key),
        };
    }
    if let Command::Compass(command)|Command::Douyin(command) = &cli.command {
        if cli.unlock { return Err("invalid_arguments") }
        return compass::execute(command,key,matches!(&cli.command,Command::Douyin(_)))
    }
    let init = matches!(cli.command, Command::Auth(AuthCommand::Init));
    match &cli.command {
        Command::Login {
            shop,
            browser,
            profile_dir,
            save_login,
            open_official,
            platform,
            client_input,
            ..
        } => {
            if *client_input && (*platform != Platform::Douyin || !cli.windows_user) {
                return Err("invalid_arguments");
            }
            if shop.is_some() || browser.is_some() || profile_dir.is_some() || *save_login {
                return Err("legacy_login_forbidden");
            }
            if !open_official {
                return Err(UNAVAILABLE);
            }
        }
        Command::Auth(AuthCommand::Remove { confirm: false }) => {
            return Err("confirmation_required")
        }
        Command::Auth(AuthCommand::Init | AuthCommand::List) if key.is_some() => {
            return Err("invalid_arguments")
        }
        Command::Auth(AuthCommand::Remove { .. } | AuthCommand::Status { .. } | AuthCommand::CheckSession | AuthCommand::Relogin | AuthCommand::CompassLogin{..}|AuthCommand::AddShop{..}) if key.is_none() => {
            return Err(MISSING)
        }
        Command::Auth(_) | Command::Shops { .. } => (),
        Command::Cred(c) if matches!(c.command, CredCommand::List { .. }) => (),
        Command::Cred(_) => return Err("legacy_login_forbidden"),
        _ if key.is_none() => return Err("authorization_missing"),
        _ => (),
    }
    if let Command::Collect(c)=&cli.command {
        if cli.windows_user && c.platform==Some(Platform::Douyin) && !c.all &&
           c.shop.is_empty() && c.output_dir.is_none() && !c.experience && c.kuaishou_refund_basis.is_none() {
            let date=c.date.unwrap_or_else(crate::model::yesterday);
            if date>crate::model::yesterday(){return Err("invalid_arguments")}
            let root=crate::runtime::data()?.join("douyin-user-v1");
            let v=user_vault::open(root,false)?;
            if date!=crate::model::yesterday(){return Err("invalid_arguments")}
            return douyin::compass(&v,key.ok_or(MISSING)?,date,c);
        }
    }
    let fresh = matches!(cli.command, Command::Login {platform:Platform::Douyin, open_official:true, ..});
    if fresh || cli.windows_user || matches!(cli.command,Command::Auth(AuthCommand::CheckSession | AuthCommand::Relogin | AuthCommand::CompassLogin{..}|AuthCommand::AddShop{..})) {
        if !fresh && !matches!(cli.command,Command::Auth(AuthCommand::List|AuthCommand::Status{..}|AuthCommand::CheckSession|AuthCommand::Relogin|AuthCommand::CompassLogin{..}|AuthCommand::AddShop{..}|AuthCommand::Remove{..})) {
            return Err("invalid_arguments")
        }
        let root=crate::runtime::data()?.join("douyin-user-v1");
        if matches!(cli.command,Command::Auth(AuthCommand::List)) && !root.try_exists().map_err(|_|IO)? {
            return Ok(json!({"accounts":[]}))
        }
        let vault=user_vault::open(root,fresh)?;
        return vault.command(&cli.command,key)
    }
    if !cli.unlock {
        return Err("vault_locked");
    }
    let secret = console::unlock(init)?;
    let root = crate::runtime::data()?.join("auth223-v1");
    let vault = Vault::open(root, &secret, init)?;
    drop(secret);
    vault.command(&cli.command, key)
}

impl Vault {
    fn command(&self, cmd: &Command, key: Option<&str>) -> Result<Value> {
        match cmd {
            Command::Auth(AuthCommand::Init) => {
                Ok(json!({"vault":"initialized","provider":"not_connected"}))
            }
            Command::Auth(AuthCommand::List) => self.list(None),
            Command::Cred(c) => match c.command {
                CredCommand::List { platform } => self.list(platform),
                _ => Err("legacy_login_forbidden"),
            },
            Command::Shops { platform } if key.is_none() => self.list(*platform),
            Command::Login { platform: Platform::Douyin, open_official: true, login_timeout, no_save_login, client_input, .. } => {
                douyin::login(self, key, *login_timeout, !no_save_login, *client_input, None)
            }
            Command::Auth(AuthCommand::CheckSession) => douyin::check(self, key.ok_or(MISSING)?),
            Command::Auth(AuthCommand::CompassLogin{confirm:true}) => douyin::compass_login(self,key.ok_or(MISSING)?),
            Command::Auth(AuthCommand::CompassLogin{confirm:false}) => Err("confirmation_required"),
            Command::Auth(AuthCommand::AddShop{next:true}) => douyin::add_shop(self,key.ok_or(MISSING)?),
            Command::Auth(AuthCommand::AddShop{next:false}) => Err("confirmation_required"),
            Command::Auth(AuthCommand::Relogin) => douyin::relogin(self, key.ok_or(MISSING)?),
            Command::Login {
                platform,
                open_official: true,
                ..
            } => self.login(&official::Official(*platform), key),
            Command::Auth(AuthCommand::Remove { confirm: true }) => {
                if let Some(result) = douyin::remove(self, key.ok_or(MISSING)?)? { return Ok(result); }
                let lock = self.lock(key.ok_or(MISSING)?, false)?;
                let mut r = lock.record()?;
                lock.revoke(&mut r)?;
                lock.profile_status(&r, None)
            }
            Command::Auth(AuthCommand::Status { scope }) => {
                if let Some(result) = douyin::status(self, key.ok_or(MISSING)?)? { return Ok(result); }
                let lock = self.lock(key.ok_or(MISSING)?, false)?;
                lock.profile_status(&lock.record()?, scope.as_deref())
            }
            _ => {
                let k = key.ok_or(MISSING)?;
                let platform = self.lock(k, false)?.record()?.subject.platform;
                let scope = match cmd {
                    Command::Shops { platform: p } if p.is_none_or(|v| v == platform) => {
                        return self
                            .command(&Command::Auth(AuthCommand::Status { scope: None }), key)
                    }
                    Command::Collect(c)
                        if !c.all
                            && c.shop.is_empty()
                            && c.platform.is_none_or(|p| p == platform) =>
                    {
                        match platform {
                            Platform::Douyin => "daily.core",
                            Platform::Wangdiantong => "shipping.detail",
                            _ => "daily.trade",
                        }
                    }
                    Command::Stockin(s) if platform == Platform::Wangdiantong => match &s.command {
                        StockinCommand::Warehouses { common, .. } if common.shop.is_none() => {
                            "stockin.warehouses"
                        }
                        StockinCommand::Sku { common, .. } if common.shop.is_none() => {
                            "stockin.sku"
                        }
                        StockinCommand::List { common, .. } if common.shop.is_none() => {
                            "stockin.list"
                        }
                        StockinCommand::Detail { common, .. } if common.shop.is_none() => {
                            "stockin.detail"
                        }
                        _ => return Err(WRONG),
                    },
                    _ => return Err(WRONG),
                };
                if platform == Platform::Kuaishou {
                    let required = crate::platforms::kuaishou::DAILY;
                    let lock = self.lock(k, false)?;
                    let record = lock.record()?;
                    record.kuaishou_preflight(required, now()?)?;
                    // A matching local grant alone is not a provider permit.
                    return Err(UNAVAILABLE);
                }
                let provider = official::Official(platform);
                // This build has no approved production adapters. Never return an
                // unchecked API body as a business report or infer a write endpoint.
                self.read_authorized(k, &provider, scope)?;
                Err(UNAVAILABLE)
            }
        }
    }
}
type Result<T> = std::result::Result<T, &'static str>;
const IO: &str = "authorization_storage_unavailable";
const WRONG: &str = "identity_mismatch";
const MISSING: &str = "binding_required";
const UNKNOWN: &str = "identity_unverified";
const UNAVAILABLE: &str = "provider_not_connected";
const REAUTH: &str = "authorization_expired";
const DENIED: &str = "permission_denied";
const REVOKED: &str = "authorization_revoked";
const CONFLICT: &str = "binding_conflict";
fn now() -> Result<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "clock_invalid")?
        .as_secs())
}
fn valid_key(k: &str) -> bool {
    k.len() == 64
        && k.bytes()
            .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f'))
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone)]
#[serde(deny_unknown_fields)]
struct Identity {
    platform: Platform,
    store_id: String,
    account_id: String,
}
impl Identity {
    fn key(&self) -> Result<String> {
        for id in [&self.store_id, &self.account_id] {
            if id.is_empty()
                || id.len() > 128
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-.:".contains(&b))
                || matches!(id.as_str(), "0" | "unknown" | "null" | "undefined")
            {
                return Err(UNKNOWN);
            }
        }
        let mut h = Sha256::new();
        h.update(b"XSF223/subject/1");
        for x in [self.platform.key(), &self.store_id, &self.account_id] {
            h.update((x.len() as u32).to_be_bytes());
            h.update(x.as_bytes())
        }
        Ok(format!("{:x}", h.finalize()))
    }
}

// No Debug or log representation. This cache is part of the sealed record,
// so it cannot be independently copied or resurrected after revocation.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Access {
    token: String,
    expires: u64,
    scopes: Vec<String>,
    refresh: Option<String>,
    refresh_until: u64,
}
impl Drop for Access {
    fn drop(&mut self) {
        self.token.zeroize();
        self.refresh.zeroize();
    }
}
impl Access {
    fn valid(&self, t: u64) -> bool {
        self.expires > t
            && !self.token.is_empty()
            && self.token.len() <= 16384
            && self.token.bytes().all(|x| x.is_ascii_graphic())
    }
    fn permits(&self, scope: &str) -> bool {
        !scope.is_empty() && self.scopes.iter().any(|s| s == scope)
    }
}
const PROFILE_INVALID: &str = "profile_unverified";

// The proof establishes the account. This separate check establishes that
// the actual profile committed for it is still the one at the recorded path.
#[derive(Serialize, Deserialize, PartialEq, Eq, Clone)]
struct ProfileStamp {
    root: storage::DirectoryId,
    default: storage::DirectoryId,
}
impl ProfileStamp {
    fn inspect(root: &Path) -> Result<Self> {
        let id = storage::directory_id(root).map_err(|_| PROFILE_INVALID)?;
        let default = storage::directory_id(&root.join("Default")).map_err(|_| PROFILE_INVALID)?;
        for file in [
            root.join("Local State"),
            root.join("Default").join("Preferences"),
        ] {
            regular(&file, false).map_err(|_| PROFILE_INVALID)?;
            if file.symlink_metadata().map_err(|_| PROFILE_INVALID)?.len() == 0 {
                return Err(PROFILE_INVALID);
            }
        }
        Ok(Self { root: id, default })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    subject: Identity,
    display: String,
    profile: String,
    // Older rows remain readable, but cannot claim ownership of a directory.
    #[serde(default)]
    stamp: Option<ProfileStamp>,
    revision: u64,
    verified_at: u64,
    cache: Option<Access>,
    renewing: bool,
    revoked: bool,
}
impl Record {
    fn kuaishou_preflight(&self, required: &[&str], t: u64) -> Result<()> {
        if self.subject.platform != Platform::Kuaishou { return Err(WRONG); }
        if self.revoked { return Err(REVOKED); }
        if self.renewing { return Err(REAUTH); }
        let access = self.cache.as_ref().ok_or(UNAVAILABLE)?;
        if !access.valid(t) { return Err(REAUTH); }
        if required.is_empty() || required.iter().any(|scope| !access.permits(scope)) {
            return Err(DENIED);
        }
        Ok(())
    }

    fn kuaishou_status(&self, required: &[&str], t: u64) -> Value {
        let missing: Vec<_> = required.iter().copied().filter(|scope| {
            !self.cache.as_ref().is_some_and(|a| a.permits(scope))
        }).collect();
        let error = self.kuaishou_preflight(required, t).err();
        json!({"required":required, "missing":missing, "localGrantValid":error.is_none(),
            "localError":error, "providerConnected":false, "dispatchAllowed":false})
    }

    fn status(&self, key: &str, scope: Option<&str>, t: u64) -> Value {
        let http = match &self.cache {
            _ if self.revoked => "revoked",
            _ if self.renewing => "reauthorization_required",
            None => "not_connected",
            Some(a) if !a.valid(t) => "expired",
            Some(a) if a.scopes.is_empty() || scope.is_some_and(|s| !a.permits(s)) => {
                "insufficient_scope"
            }
            Some(_) => "valid",
        };
        let mut status = json!({"binding":key,"platform":self.subject.platform.key(),"browser":if self.revoked{"unbound"}else{"login_verified"},"verified_at":self.verified_at,"http":http,"revision":self.revision});
        if self.subject.platform == Platform::Kuaishou {
            status["capabilities"] = json!({
                "daily":self.kuaishou_status(crate::platforms::kuaishou::DAILY, t),
                "invoices":self.kuaishou_status(crate::platforms::kuaishou::INVOICES, t)
            });
        }
        status
    }
}

// The provider must verify BOTH stable IDs and the official authorization result.
// Neither an argv shop name nor browser completion is an identity assertion.
struct Verified {
    subject: Identity,
    display: String,
    cache: Option<Access>,
}
trait Provider {
    fn platform(&self) -> Platform;
    fn login(&self, staging: &Path) -> Result<Verified>;
    // Only a compiled, trusted provider can select a destination. Never use
    // caller-controlled URLs or accept endpoint data in a stored grant.
    fn read_route(&self, _subject: &Identity, _scope: &str) -> Result<reqwest::Url> {
        Err(UNAVAILABLE)
    }
    fn renewal_allowed(&self) -> bool {
        false
    }
    fn renew(&self, _subject: &Identity, _refresh: &str) -> Result<(Identity, Access)> {
        Err(REAUTH)
    }
}
struct Vault(PathBuf, cipher::Db);
struct Locked<'a> {
    db: &'a cipher::Db,
    key: String,
    dir: PathBuf,
    _lock: File,
}
impl Locked<'_> {
    fn read(&self) -> Result<Option<Record>> {
        let Some(data) = self.db.read(&self.key)? else {
            return Ok(None);
        };
        let r: Record = serde_json::from_slice(&data).map_err(|_| "protected_record_invalid")?;
        if r.subject.key()? != self.key || !safe_profile(&r.profile) || r.revision == 0 {
            return Err(WRONG);
        }
        Ok(Some(r))
    }
    fn record(&self) -> Result<Record> {
        self.read()?.ok_or(MISSING)
    }
    fn save(&self, r: &Record) -> Result<()> {
        if r.subject.key()? != self.key || !safe_profile(&r.profile) {
            return Err(WRONG);
        }
        let bytes = Zeroizing::new(serde_json::to_vec(r).map_err(|_| IO)?);
        if bytes.len() > 65536 {
            return Err(IO);
        }
        self.db.save(&self.key, &bytes)
    }
    fn verified_path(&self, r: &Record) -> Result<PathBuf> {
        if r.subject.key()? != self.key || !safe_profile(&r.profile) {
            return Err(WRONG);
        }
        let path = self.dir.join(&r.profile);
        let stamp = r.stamp.as_ref().ok_or(PROFILE_INVALID)?;
        if ProfileStamp::inspect(&path)? != *stamp {
            return Err(PROFILE_INVALID);
        }
        Ok(path)
    }
    // Only account management resolves profiles. HTTP never depends on one.
    fn bound_profile(&self, r: &Record) -> Result<PathBuf> {
        if r.revoked {
            return Err(REVOKED);
        }
        self.verified_path(r)
    }
    fn profile_status(&self, r: &Record, scope: Option<&str>) -> Result<Value> {
        let mut status = r.status(&self.key, scope, now()?);
        status["profile"] = match self.bound_profile(r) {
            Ok(_) => json!("bound"),
            Err(REVOKED) => json!("unbound"),
            Err(_) => {
                status["browser"] = json!("unverified");
                json!("unverified")
            }
        };
        Ok(status)
    }
    fn revoke(&self, r: &mut Record) -> Result<()> {
        if !r.revoked {
            r.cache = None;
            r.revoked = true;
            r.renewing = false;
            r.revision += 1;
            self.save(r)?;
        }
        let profile = self.dir.join(&r.profile);
        if profile.try_exists().map_err(|_| IO)? {
            let owned = self
                .verified_path(r)
                .map_err(|_| "revoked_profile_unverified")?;
            fs::remove_dir_all(owned).map_err(|_| "revoked_profile_busy")?;
        }
        Ok(())
    }
}
fn safe_profile(name: &str) -> bool {
    name.starts_with("profile-")
        && name.len() == 32
        && name[8..].bytes().all(|c| c.is_ascii_alphanumeric())
}
impl Vault {
    fn open(root: PathBuf, key: &[u8], create: bool) -> Result<Self> {
        if key.is_empty() {
            return Err("vault_locked");
        }
        storage::private_root(&root)?;
        let db = cipher::Db::open(&root, key, create)?;
        Ok(Self(root, db))
    }
    fn lock(&self, key: &str, create: bool) -> Result<Locked<'_>> {
        if !valid_key(key) {
            return Err(MISSING);
        }
        let dir = self.0.join(key);
        if create {
            match fs::create_dir(&dir) {
                Ok(()) => (),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                _ => return Err(IO),
            }
        }
        if !dir.try_exists().map_err(|_| IO)? {
            return Err(MISSING);
        }
        regular(&dir, true)?;
        let path = dir.join("account.lock");
        if path.try_exists().map_err(|_| IO)? {
            regular(&path, false)?;
        }
        let lock = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)
            .map_err(|_| IO)?;
        lock.lock().map_err(|_| "account_busy")?;
        Ok(Locked {
            db: &self.1,
            key: key.into(),
            dir,
            _lock: lock,
        })
    }
    fn login(&self, provider: &impl Provider, expected: Option<&str>) -> Result<Value> {
        let old = if let Some(key) = expected {
            let lock = self.lock(key, false)?;
            let r = lock.record()?;
            if r.subject.platform != provider.platform() {
                return Err(WRONG);
            }
            if !r.revoked {
                lock.bound_profile(&r)?;
            }
            Some(r)
        } else {
            None
        };
        let stage = tempfile::Builder::new()
            .prefix("profile-")
            .rand_bytes(24)
            .tempdir_in(&self.0)
            .map_err(|_| IO)?;
        let proof = provider.login(stage.path())?;
        let key = proof.subject.key()?;
        if proof.subject.platform != provider.platform() || expected.is_some_and(|s| s != key) {
            return Err(WRONG);
        }
        let t = now()?;
        if proof.cache.as_ref().is_some_and(|a| !a.valid(t)) {
            return Err(REAUTH);
        }
        let stamp = ProfileStamp::inspect(stage.path())?;
        let lock = self.lock(&key, true)?;
        let current = lock.read()?;
        if current.as_ref().map(|r| r.revision) != old.as_ref().map(|r| r.revision) {
            return Err(CONFLICT);
        }
        if let Some(previous) = current.as_ref().filter(|r| !r.revoked) {
            lock.bound_profile(previous)?;
        }
        let profile = stage
            .path()
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or(IO)?
            .to_owned();
        if !safe_profile(&profile) {
            return Err(IO);
        }
        let record = Record {
            subject: proof.subject,
            display: proof.display,
            profile,
            stamp: Some(stamp),
            revision: old.as_ref().map_or(1, |r| r.revision + 1),
            verified_at: t,
            cache: proof.cache,
            renewing: false,
            revoked: false,
        };
        let dest = lock.dir.join(&record.profile);
        regular(stage.path(), true)?;
        fs::rename(stage.path(), &dest).map_err(|_| IO)?;
        let committed = lock.bound_profile(&record)?;
        if let Err(e) = lock.save(&record) {
            let _ = fs::remove_dir_all(committed);
            return Err(e);
        }
        let mut status = lock.profile_status(&record, None)?;
        if let Some(r) = old.filter(|r| !r.revoked) {
            if lock
                .bound_profile(&r)
                .and_then(|p| fs::remove_dir_all(p).map_err(|_| IO))
                .is_err()
            {
                status["retired_profile_cleanup_pending"] = json!(true);
            }
        }
        Ok(status)
    }
    fn list(&self, platform: Option<Platform>) -> Result<Value> {
        let mut rows = Vec::new();
        for item in fs::read_dir(&self.0).map_err(|_| IO)? {
            let k = item
                .map_err(|_| IO)?
                .file_name()
                .to_string_lossy()
                .into_owned();
            if !valid_key(&k) {
                continue;
            }
            let lock = self.lock(&k, false)?;
            match lock.read() {
                Ok(Some(r)) if platform.is_none_or(|p| p == r.subject.platform) => {
                    rows.push(lock.profile_status(&r, None)?)
                }
                Ok(Some(_)) => (),
                _ => rows.push(json!({"binding":k,"browser":"unverified","http":"unavailable"})),
            }
        }
        if platform.is_none_or(|p| p == Platform::Douyin) {
            rows.extend(douyin::list(self)?);
        }
        Ok(json!({"accounts":rows,"legacy":"binding_required","provider":"not_connected"}))
    }
    fn read_authorized(
        &self,
        key: &str,
        provider: &impl Provider,
        scope: &str,
    ) -> Result<Zeroizing<Vec<u8>>> {
        use std::io::Read;
        use std::time::Duration;
        let subject = self.lock(key, false)?.record()?.subject;
        self.authorized(key, provider, scope, |token| {
            let route = provider.read_route(&subject, scope)?;
            let local = cfg!(test)
                && route.scheme() == "http"
                && route.host_str() == Some("127.0.0.1")
                && route.port().is_some();
            if (!local && route.scheme() != "https")
                || !route.username().is_empty()
                || route.password().is_some()
                || route.fragment().is_some()
            {
                return Err(UNAVAILABLE);
            }
            let http = reqwest::blocking::Client::builder()
                .https_only(!local)
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .retry(reqwest::retry::never())
                .connect_timeout(Duration::from_secs(3))
                .timeout(Duration::from_secs(10))
                .build()
                .map_err(|_| UNAVAILABLE)?;
            let response = http
                .get(route)
                .bearer_auth(token)
                .header("Cache-Control", "no-store")
                .send()
                .map_err(|_| "transport_error")?;
            match response.status().as_u16() {
                401 => return Err(REAUTH),
                403 => return Err(DENIED),
                429 => return Err("rate_limited"),
                200..=299 => (),
                _ => return Err("http_error"),
            }
            let mut bytes = Zeroizing::new(Vec::new());
            const MAX: u64 = 16 * 1024 * 1024;
            response
                .take(MAX + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| "incomplete_response")?;
            if bytes.len() as u64 > MAX {
                return Err("response_too_large");
            }
            Ok(bytes)
        })
    }
    // Hold the per-account lock through the request. Revocation and rotation cannot
    // race a cached bearer. A crash during rotation leaves a durable stop marker.
    fn authorized<T>(
        &self,
        key: &str,
        provider: &impl Provider,
        scope: &str,
        send: impl FnOnce(&str) -> Result<T>,
    ) -> Result<T> {
        let lock = self.lock(key, false)?;
        let mut r = lock.record()?;
        if r.subject.platform != provider.platform() {
            return Err(WRONG);
        }
        if r.revoked {
            return Err(REVOKED);
        }
        if r.renewing {
            return Err(REAUTH);
        }
        let a = r.cache.as_ref().ok_or(UNAVAILABLE)?;
        let t = now()?;
        if !a.permits(scope) {
            return Err(DENIED);
        }
        if !a.valid(t) {
            if !provider.renewal_allowed() || a.refresh_until <= t {
                return Err(REAUTH);
            }
            let secret = a
                .refresh
                .as_deref()
                .filter(|s| !s.is_empty())
                .ok_or(REAUTH)?;
            r.renewing = true;
            lock.save(&r)?;
            let (identity, next) = match provider.renew(&r.subject, secret) {
                Err(REVOKED) => {
                    lock.revoke(&mut r)?;
                    return Err(REVOKED);
                }
                other => other?,
            };
            if identity != r.subject {
                return Err(WRONG);
            }
            if !next.valid(now()?) {
                return Err(REAUTH);
            }
            if next.scopes.iter().any(|s| !a.permits(s)) {
                return Err(DENIED);
            }
            r.cache = Some(next);
            r.revision += 1;
            r.renewing = false;
            lock.save(&r)?;
        }
        let a = r.cache.as_ref().ok_or(REAUTH)?;
        if !a.valid(now()?) {
            return Err(REAUTH);
        }
        if !a.permits(scope) {
            return Err(DENIED);
        }
        let result = send(&a.token);
        match &result {
            Err(e) if *e == REVOKED => lock.revoke(&mut r)?,
            Err(e) if *e == REAUTH => {
                r.cache = None;
                r.renewing = true;
                r.revision += 1;
                lock.save(&r)?;
            }
            Err(e) if *e == DENIED => {
                if let Some(a) = &mut r.cache {
                    a.scopes.retain(|s| s != scope)
                }
                r.revision += 1;
                lock.save(&r)?;
            }
            _ => (),
        }
        result
    }
}
