//! A successful browser round trip is a saved session, never an API grant.
//! Session IDs are random local handles, not hashes of user-provided identities.
use super::*;
use std::io::{Read, Write};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::process::{Command as Child, Stdio};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Session {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    compass: Option<Box<Session>>,
    shop: String,
    account: String,
    #[serde(default)]
    user: String,
    #[serde(default)]
    password: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stamp: Option<ProfileStamp>,
    cookies: String,
    verified_at: u64,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.cookies.zeroize();
        self.user.zeroize();
        self.password.zeroize();
    }
}
impl Session {
    fn summary(&self, id: &str) -> Value {
        json!({"platform":"douyin","binding":id,"session":true,"browser":"session_checked","compass_saved":self.compass.is_some(),
            "compass_verified_at":self.compass.as_ref().map(|s|s.verified_at),
            "verified_at":self.verified_at,"shop":self.shop,"http":"not_connected"})
    }
    fn same(&self, other: &Self) -> bool {
        self.shop == other.shop && self.account == other.account
    }
}

fn exists(v: &Vault) -> Result<bool> {
    Ok(v.1
        .query(
            c"SELECT 1 FROM sqlite_master WHERE type='table' AND name='douyin_sessions'",
            &[],
        )?
        .is_some())
}
fn read(v: &Vault, id: &str) -> Result<Option<Session>> {
    if !valid_key(id) {
        return Err(MISSING);
    }
    if !exists(v)? {
        return Ok(None);
    }
    v.1.query(
        c"SELECT data FROM douyin_sessions WHERE id=?1",
        &[id.as_bytes()],
    )?
    .map(|b| serde_json::from_slice(&b).map_err(|_| IO))
    .transpose()
}
fn save(v: &Vault, id: &str, s: &Session, old: Option<&Session>) -> Result<()> {
    if !valid_key(id) || s.shop.trim().is_empty() || s.cookies.is_empty() {
        return Err(UNKNOWN);
    }
    if old.is_some_and(|r| !r.same(s)) {
        return Err(WRONG);
    }
    let data = Zeroizing::new(serde_json::to_vec(s).map_err(|_| IO)?);
    if data.len() > 120000 {
        return Err("session_too_large");
    }
    if let Some(old) = old {
        let prev = Zeroizing::new(serde_json::to_vec(old).map_err(|_| IO)?);
        v.1.query(
            c"UPDATE douyin_sessions SET data=?1 WHERE id=?2 AND data=?3",
            &[&data, id.as_bytes(), &prev],
        )?;
        if v.1
            .query(c"SELECT changes()", &[])?
            .as_deref()
            .map(Vec::as_slice)
            != Some(b"1")
        {
            return Err(CONFLICT);
        }
    } else {
        v.1.query(c"CREATE TABLE IF NOT EXISTS douyin_sessions (id BLOB PRIMARY KEY, data BLOB NOT NULL) WITHOUT ROWID",&[])?;
        v.1.query(
            c"INSERT INTO douyin_sessions(id,data) VALUES(?1,?2)",
            &[id.as_bytes(), &data],
        )?;
    }
    Ok(())
}
pub(super) fn status(v: &Vault, id: &str) -> Result<Option<Value>> {
    let Some(s)=read(v,id)? else{return Ok(None)};
    let mut row=s.summary(id);
    row["accountHint"]=json!(lifecycle::hint(&s.user));
    lifecycle::read(v,id)?.show(&mut row,!s.cookies.is_empty());
    Ok(Some(row))
}
pub(super) fn list(v: &Vault) -> Result<Vec<Value>> {
    let mut rows = Vec::new();
    if !exists(v)? {
        return Ok(rows);
    }
    let mut last = String::new();
    while let Some(b) = v.1.query(
        c"SELECT id FROM douyin_sessions WHERE id>?1 ORDER BY id LIMIT 1",
        &[last.as_bytes()],
    )? {
        let id = std::str::from_utf8(&b).map_err(|_| IO)?;
        if let Some(row) = status(v, id)? {
            rows.push(row)
        }
        last = id.to_owned();
    }
    Ok(rows)
}
pub(super) fn remove(v: &Vault, id: &str) -> Result<Option<Value>> {
    let _guard=lifecycle::lock(v,id)?;
    let Some(previous) = read(v, id)? else {
        return Ok(None);
    };
    if let Some(c) = &previous.compass {
        if let Some(dir) = known_profile(v, c)? {
            fs::remove_dir_all(dir).map_err(|_| "revoked_profile_busy")?;
        }
    }
    if let Some(dir) = known_profile(v, &previous)? {
        fs::remove_dir_all(dir).map_err(|_| "revoked_profile_busy")?;
    }
    lifecycle::atomic(v,||{
        v.1.query(c"DELETE FROM douyin_sessions WHERE id=?1", &[id.as_bytes()])?;
        lifecycle::remove(v,id)
    })?;
    Ok(Some(
        json!({"session":true,"removed":true,"http":"not_connected"}),
    ))
}

#[derive(Serialize)]
struct Request<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    exclude: Option<&'a [String]>,
    profile: &'a Path,
    shop: &'a str,
    user: &'a str,
    password: &'a str,
    cookies: &'a str,
    timeout: u64,
}
#[derive(Deserialize)]
struct Reply {
    error: Option<String>,
    session: Option<Session>,
}
fn invoke_worker(req: impl Serialize, script: (&'static str, &'static str)) -> Result<Zeroizing<Vec<u8>>> {
    invoke_bounded(req,script,131072)
}
pub(super) fn invoke_bounded(req: impl Serialize, script: (&'static str, &'static str), limit: u64) -> Result<Zeroizing<Vec<u8>>> {
    let (platform, source) = script;
    let root = crate::runtime::root()?;
    let runtime = root.join("packages").join(platform);
    if !runtime.is_dir() || !root.join("node_modules/playwright-core/package.json").is_file() {
        return Err("login_runtime_missing");
    }
    let missing = "login_runtime_missing";
    let mut cmd = Child::new(if cfg!(windows) { "node.exe" } else { "node" });
    if onboarding::progress_enabled() {
        cmd.env("OMNISHOP_LOGIN_PROGRESS","1");
    } else {
        cmd.env_remove("OMNISHOP_LOGIN_PROGRESS");
    }
    #[cfg(windows)]
    cmd.creation_flags(0x08000000);
    cmd.current_dir(&runtime)
        .args(["--input-type=module", "-e", source])
        .env_remove("NODE_OPTIONS")
        .env_remove("NODE_PATH")
        .env_remove("DEBUG")
        .env_remove("PWDEBUG")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(if onboarding::progress_enabled() {Stdio::piped()} else {Stdio::null()});
    let mut child = cmd.spawn().map_err(|_| missing)?;
    let progress=child.stderr.take().map(|pipe| std::thread::spawn(move || onboarding::relay(pipe)));
    let data = Zeroizing::new(serde_json::to_vec(&req).map_err(|_| IO)?);
    let mut bytes = Zeroizing::new(Vec::new());
    let result = (|| {
        child
            .stdin
            .take()
            .ok_or(IO)?
            .write_all(&data)
            .map_err(|_| IO)?;
        child
            .stdout
            .take()
            .ok_or(IO)?
            .take(limit+1)
            .read_to_end(&mut bytes)
            .map_err(|_| IO)?;
        if bytes.len() as u64 > limit {
            return Err("session_too_large");
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = child.kill();
    }
    let exit = child.wait().map_err(|_| IO)?;
    if let Some(reader)=progress { let _=reader.join(); }
    result?;
    if !exit.success() {
        return Err("login_interrupted");
    }
    Ok(bytes)
}

// No reports during a login or explicit recheck. Commit only a verified shop ID.
fn identity(s:&Session,compass:bool)->Result<String>{
    if onboarding::progress_enabled(){eprintln!("  · 正在通过独立 HTTP 核对店铺身份。");}
    let source=if compass{worker!("compass", "compass.mjs")}else{worker!("douyin", "workbench-entry.mjs")};
    #[derive(Serialize)]
    #[serde(rename_all="camelCase")]
    struct Probe<'a>{shop:&'a str,cookies:&'a str,identity_only:bool,selection:[String;0],date:chrono::NaiveDate}
    let bytes=invoke_worker(Probe{shop:&s.shop,cookies:&s.cookies,identity_only:true,selection:[],date:crate::model::yesterday()},source)?;
    let reply:Value=serde_json::from_slice(&bytes).map_err(|_|UNKNOWN)?;
    if reply["verified"]!=true{return Err(match reply["reason"].as_str(){
        Some("wrong_shop"|"identity_changed")=>WRONG,
        Some("expired"|"login_required"|"no_compass_cookie")=>"login_required",
        Some("rate_limited")=>"rate_limited",
        Some("permission_denied")=>DENIED,
        Some("platform_risk"|"platform_rejected")=>"platform_rejected",
        _=>UNKNOWN,
    })}
    if reply["before"]!=reply["after"]||reply["before"]["name"]!=s.shop{return Err(WRONG)}
    Ok(reply["before"]["id"].as_str().filter(|id|!id.is_empty()&&*id!="0").ok_or(UNKNOWN)?.to_owned())
}
pub(super) fn compass_login(v: &Vault, id: &str) -> Result<Value> {
    let _guard=lifecycle::lock(v,id)?;
    let prior = read(v, id)?.ok_or(MISSING)?;
    if prior.user.is_empty() || prior.password.is_empty() {
        return Err(INPUT);
    }
    let dir = stage(v)?;
    let bytes = invoke_worker(
        Request {
            profile: dir.path(),
            shop: &prior.shop,
            user: &prior.user,
            password: &prior.password,
            timeout: 600,
            exclude: None,
            cookies: "",
        },
        worker!("compass", "compass-login.mjs"),
    )?;
    let mut session = parse_session(&bytes)?;
    if session.shop != prior.shop || session.cookies.is_empty() {
        return Err(WRONG);
    }
    attach(&mut session, dir.path())?;
    let mut updated = read(v, id)?.ok_or(MISSING)?;
    if updated.verified_at != prior.verified_at || updated.profile != prior.profile {
        return Err(CONFLICT);
    }
    let old = prior
        .compass
        .as_ref()
        .map(|r| known_profile(v, r))
        .transpose()?
        .flatten();
    let sid=identity(&session,true)?;
    updated.compass = Some(Box::new(session));
    lifecycle::atomic(v,||{
        save(v,id,&updated,Some(&prior))?;
        lifecycle::read(v,id)?.authorized(v,id,true,&sid,true)
    })?;
    let _ = dir.keep();
    if let Some(dir) = old {
        let _ = fs::remove_dir_all(dir);
    }
    status(v,id)?.ok_or(MISSING)
}

pub(super) fn workbench(
    v: &Vault,
    id: &str,
    date: chrono::NaiveDate,
    selection: &[String],
    chat: Option<&Value>,
) -> Result<Value> {
    #[derive(Serialize)]
    struct Workbench<'a> {
        #[serde(rename="shopId")]
        shop_id:Option<&'a str>,
        shop: &'a str,
        cookies: &'a str,
        date: chrono::NaiveDate,
        selection: &'a [String],
        #[serde(skip_serializing_if = "Option::is_none")]
        chat: Option<&'a Value>,
    }
    let _guard=lifecycle::lock(v,id)?;
    let health=lifecycle::read(v,id)?;
    health.allow(false)?;
    let r = read(v, id)?.ok_or(MISSING)?;
    lifecycle::check_age(r.verified_at)?;
    let job = Workbench {
        shop_id:health.shop_id.as_deref(),
        shop: &r.shop,
        cookies: &r.cookies,
        date,
        selection,
        chat,
    };
    let bytes = invoke_worker(job, worker!("douyin", "workbench-entry.mjs"))?;
    let report: Value = serde_json::from_slice(&bytes).map_err(|_| "invalid_response")?;
    if report["target"] != r.shop || report["date"] != date.to_string() {
        return Err(WRONG);
    }
    health.observe(v,id,false,&report)?;
    if report["verified"] != true && report["sections"].is_array() {
        return Err(UNKNOWN);
    }
    Ok(report)
}
pub(super) fn compass(
    v: &Vault,
    id: &str,
    date: chrono::NaiveDate,
    options: &crate::args::Collect,
) -> Result<Value> {
    query(
        v,
        id,
        date,
        ReadOptions {
            section: options.section.as_deref(),
            report: options.compass_report.as_deref(),
            ..Default::default()
        },
    )
}

#[derive(Serialize, Default)]
pub(super) struct ReadOptions<'a> {
    pub selection: Option<&'a [String]>,
    pub section: Option<&'a str>,
    pub report: Option<&'a str>,
}

pub(super) fn query(
    v: &Vault,
    id: &str,
    date: chrono::NaiveDate,
    options: ReadOptions<'_>,
) -> Result<Value> {
    #[derive(Serialize)]
    struct ReadJob<'a> {
        #[serde(rename="shopId")]
        shop_id:Option<&'a str>,
        #[serde(flatten)]
        options: ReadOptions<'a>,
        shop: &'a str,
        date: chrono::NaiveDate,
        cookies: &'a str,
    }
    let _guard=lifecycle::lock(v,id)?;
    let health=lifecycle::read(v,id)?;
    health.allow(true)?;
    let record = read(v, id)?.ok_or(MISSING)?;
    let session = record.compass.as_deref().ok_or("compass_login_required")?;
    if session.shop != record.shop {
        return Err(WRONG);
    }
    lifecycle::check_age(session.verified_at)?;
    let job = ReadJob {
        shop_id:health.shop_id.as_deref(),
        options,
        shop: &record.shop,
        date,
        cookies: &session.cookies,
    };
    let bytes = invoke_worker(job, worker!("compass", "compass.mjs"))?;
    let report: Value = serde_json::from_slice(&bytes).map_err(|_| "compass_invalid_response")?;
    if report["target"] != record.shop || report["date"] != date.to_string() {
        return Err(WRONG);
    }
    health.observe(v,id,true,&report)?;
    if report["verified"] != true
        && ["metrics", "observed", "series", "score"]
            .iter()
            .any(|k| report.get(*k).is_some())
    {
        return Err(UNKNOWN);
    }
    Ok(report)
}

fn run(req: Request<'_>) -> Result<Session> {
    let bytes = invoke_worker(req, worker!("douyin", "worker.mjs"))?;
    parse_session(&bytes)
}
fn parse_session(bytes: &[u8]) -> Result<Session> {
    let reply: Reply = serde_json::from_slice(bytes).map_err(|_| "login_interrupted")?;
    if let Some(mut s) = reply.session {
        if s.shop.is_empty() || s.shop.len() > 512 || s.account.len() > 512 {
            return Err(UNKNOWN);
        }
        s.verified_at = now()?;
        return Ok(s);
    }
    Err(match reply.error.as_deref() {
        Some("browser") => "login_runtime_missing",
        Some("duplicate") => "shop_exists",
        Some("too_large") => "session_too_large",
        Some("form") => "login_form_changed",
        Some("timeout") => "login_timeout",
        Some("invalid") => "login_input_invalid",
        Some("closed") => "login_interrupted",
        Some("identity") => UNKNOWN,
        Some("mismatch") => WRONG,
        Some("expired") => "session_not_restored",
        Some("verification_required") => "verification_required",
        Some("rate_limited") => "rate_limited",
        Some("permission_denied") => DENIED,
        Some("network") => "login_network_error",
        _ => "login_interrupted",
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Credentials {
    #[serde(default)]
    shop: String,
    user: String,
    password: String,
}
impl Drop for Credentials {
    fn drop(&mut self) {
        self.user.zeroize();
        self.password.zeroize();
    }
}
const INPUT: &str = "login_input_invalid";
fn read_client(input: impl Read) -> Result<Credentials> {
    let mut data = Zeroizing::new(Vec::new());
    input.take(8193).read_to_end(&mut data).map_err(|_| INPUT)?;
    if data.len() > 8192 {
        return Err(INPUT);
    }
    let mut creds: Credentials = serde_json::from_slice(&data).map_err(|_| INPUT)?;
    creds.user = creds.user.trim().to_owned();
    creds.shop = creds.shop.trim().to_owned();
    if creds.shop.chars().count() > 128 || creds.shop.chars().any(char::is_control) {
        return Err(INPUT);
    }
    if creds.password.len() > 512 || creds.password.chars().any(char::is_control) {
        return Err(INPUT);
    }
    validate_username(&creds.user)?;
    let needs_password = creds.user.contains('@');
    if needs_password != !creds.password.is_empty() { return Err(INPUT); }
    Ok(creds)
}
fn validate_username(user:&str)->Result<()>{
    if user.len()>254 || user.chars().any(|c|c.is_control() || c.is_whitespace()) {return Err(INPUT)}
    if let Some((name, domain)) = user.split_once('@') {
        if name.is_empty()
            || domain.contains('@')
            || domain.starts_with('.')
            || domain.ends_with('.')
            || !domain.contains('.')
        {
            return Err(INPUT);
        }
    } else if user.len() != 11
        || !user.starts_with('1')
        || !user.bytes().all(|x| x.is_ascii_digit())
    {
        return Err(INPUT);
    }
    Ok(())
}
fn client_credentials() -> Result<Credentials> {
    let input = std::io::stdin();
    if !storage::stdin_is_pipe() {
        return Err(INPUT);
    }
    read_client(input.lock())
}
fn known_profile(v: &Vault, s: &Session) -> Result<Option<PathBuf>> {
    let Some(name) = &s.profile else {
        return Ok(None);
    };
    if !safe_profile(name) {
        return Err(PROFILE_INVALID);
    }
    let dir = v.0.join(name);
    if Some(&ProfileStamp::inspect(&dir)?) != s.stamp.as_ref() {
        return Err(PROFILE_INVALID);
    }
    Ok(Some(dir))
}
pub(super) fn stage(v: &Vault) -> Result<tempfile::TempDir> {
    tempfile::Builder::new()
        .prefix("profile-")
        .rand_bytes(24)
        .tempdir_in(&v.0)
        .map_err(|_| IO)
}
fn attach(s: &mut Session, path: &Path) -> Result<()> {
    let name = path
        .file_name()
        .and_then(|x| x.to_str())
        .filter(|x| safe_profile(x))
        .ok_or(PROFILE_INVALID)?;
    s.stamp = Some(ProfileStamp::inspect(path)?);
    s.profile = Some(name.to_owned());
    Ok(())
}
pub(super) fn login(
    v: &Vault,
    key: Option<&str>,
    timeout: u64,
    persist: bool,
    client: bool,
    target_shop: Option<&str>,
) -> Result<Value> {
    // Never overwrite a prior session on the basis of a shop name or login hint.
    if key.is_some() {
        return Err("session_new_required");
    }
    let credentials = if client {
        client_credentials()?
    } else {
        prompt_login(target_shop)?
    };
    create_session(v, &credentials.user, &credentials.password, &credentials.shop, timeout, persist, None)
}

fn prompt_login(target_shop: Option<&str>) -> Result<Credentials> {
    let user = loop {
        let username = console::login_field("抖店邮箱或 11 位手机号（不回显，q 取消）> ")?;
        let name = username.trim();
        if name.eq_ignore_ascii_case("q") { return Err("cancelled"); }
        if validate_username(name).is_ok() { break name.to_owned(); }
        if !onboarding::progress_enabled() { return Err(INPUT); }
        eprintln!("  账号格式有误。请重新输入完整邮箱或 11 位手机号。");
    };
    let password = if user.contains('@') {
        console::login_field("抖店邮箱登录密码（不回显）> ")?.to_string()
    } else {
        String::new()
    };
    Ok(Credentials { user, password, shop: target_shop.unwrap_or_default().to_owned() })
}

pub(super) fn add_account(root:PathBuf, shop:Option<&str>) -> Result<Value> {
    // Cancelling the prompt must not leave an empty account directory.
    let credentials=prompt_login(shop)?;
    let v=user_vault::open(root,true)?;
    create_session(&v,&credentials.user,&credentials.password,&credentials.shop,600,true,None)
}

fn stored_shops(v:&Vault,user:&str)->Result<Vec<String>>{
    let mut shops=vec![];
    if !exists(v)? {return Ok(shops)}
    let mut last=String::new();
    while let Some(key)=v.1.query(c"SELECT id FROM douyin_sessions WHERE id>?1 ORDER BY id LIMIT 1",&[last.as_bytes()])?{
        last=std::str::from_utf8(&key).map_err(|_|IO)?.to_owned();
        let r=read(v,&last)?.ok_or(MISSING)?;
        if r.user.eq_ignore_ascii_case(user) {shops.push(r.shop.clone())}
    }
    Ok(shops)
}
pub(super) fn add_shop(v: &Vault, source: &str) -> Result<Value> {
    add_target(v,source,None)
}
pub(super) fn add_target(v: &Vault, source: &str, shop: Option<&str>) -> Result<Value> {
    let old = read(v, source)?.ok_or(MISSING)?;
    if old.user.is_empty() || known_profile(v, &old)?.is_none() {
        return Err(MISSING);
    }
    let excluded = stored_shops(v,&old.user)?;
    if shop.is_some_and(|name| excluded.iter().any(|s|s==name)) {return Err("shop_exists")}
    create_session(v, &old.user, &old.password, shop.unwrap_or_default(), 600, true, Some(&excluded))
}

fn create_session(
    v: &Vault,
    user: &str,
    password: &str,
    shop: &str,
    timeout: u64,
    persist: bool,
    exclude: Option<&[String]>,
) -> Result<Value> {
    if persist && exclude.is_none() && !shop.is_empty()
        && stored_shops(v,user)?.iter().any(|s|s==shop) {
        return Err("shop_exists");
    }
    let dir = stage(v)?;
    let mut s = run(Request {
        exclude,
        profile: dir.path(),
        // A supplied name is a post-login guard, never a first-login selection.
        shop: "",
        user,
        password,
        cookies: "",
        timeout,
    })?;
    if !shop.is_empty() && s.shop!=shop { return Err(WRONG); }
    if !persist {
        return Ok(
            json!({"session":false,"saved":false,"browser":"session_checked","http":"not_connected"}),
        );
    }
    attach(&mut s, dir.path())?;
    s.user = user.to_string();
    s.password = password.to_string();
    let mut random = [0; 32];
    getrandom::fill(&mut random).map_err(|_| IO)?;
    let id = format!("{:x}", Sha256::digest(random));
    let sid=identity(&s,false)?;
    lifecycle::atomic(v,||{
        if stored_shops(v,user)?.contains(&s.shop){return Err("shop_exists")}
        save(v,&id,&s,None)?;
        lifecycle::read(v,&id)?.authorized(v,&id,false,&sid,true)
    })?;
    let _ = dir.keep();
    let mut row = status(v, &id)?.ok_or(IO)?;
    row["saved"] = json!(true);
    Ok(row)
}
pub(super) fn check_http(v:&Vault,id:&str)->Result<Value>{
    let _guard=lifecycle::lock(v,id)?;
    let health=lifecycle::read(v,id)?;
    health.allow_identity_check()?;
    let s=read(v,id)?.ok_or(MISSING)?;
    lifecycle::check_age(s.verified_at)?;
    match identity(&s,false){
        Ok(sid)=>{
            if health.shop_id.as_deref().is_some_and(|x|x!=sid){
                health.check_failed(v,id,&json!({"reason":WRONG}))?;
                return Err(WRONG)
            }
            health.authorized(v,id,false,&sid,false)?;
            status(v,id)?.ok_or(MISSING)
        },
        Err(e)=>{health.check_failed(v,id,&json!({"reason":e}))?;Err(e)}
    }
}
// The binding lock is held by the caller. Never pass credentials to the
// recheck worker. The browser must close before the HTTP identity probe.
fn restore_compass(v:&Vault,id:&str,prior:&Session)->Result<()> {
    let old=prior.compass.as_deref().ok_or("compass_login_required")?;
    if old.shop!=prior.shop{return Err(WRONG)}
    let profile=known_profile(v,old)?.ok_or(PROFILE_INVALID)?;
    let bytes=invoke_worker(json!({"recheck":true,"shop":prior.shop,"profile":profile}),
        worker!("compass", "compass-login.mjs"))?;
    let mut candidate=parse_session(&bytes)?;
    if candidate.shop!=prior.shop||candidate.cookies.is_empty(){return Err(WRONG)}
    // Check the original profile stamp again before accepting a replacement.
    if known_profile(v,old)?.as_ref()!=Some(&profile){return Err(PROFILE_INVALID)}
    attach(&mut candidate,&profile)?;
    let sid=identity(&candidate,true)?;
    commit_compass(v,id,prior,candidate,&sid)
}
fn commit_compass(v:&Vault,id:&str,prior:&Session,candidate:Session,sid:&str)->Result<()> {
    if candidate.shop!=prior.shop || candidate.cookies.is_empty(){return Err(WRONG)}
    lifecycle::atomic(v,||{
        let mut next=read(v,id)?.ok_or(MISSING)?;
        next.compass=Some(Box::new(candidate));
        // Compare against the original encrypted account row. A conflicting
        // shop ID rolls back both the session replacement and the TTL.
        save(v,id,&next,Some(prior))?;
        lifecycle::read(v,id)?.authorized(v,id,true,sid,false)
    })
}
fn check_compass_locked(v:&Vault,id:&str)->Result<Value>{
    let prior=read(v,id)?.ok_or(MISSING)?;
    if prior.compass.is_none(){return Err("compass_login_required")}
    if let Err(e)=restore_compass(v,id,&prior){
        lifecycle::read(v,id)?.scope_failed(v,id,true,&json!({"reason":e}))?;
        return Err(e)
    }
    let mut row=status(v,id)?.ok_or(MISSING)?;
    row["compassCheck"]=json!({"status":"ok","verified":true});
    Ok(row)
}
pub(super) fn check_compass(v:&Vault,id:&str)->Result<Value>{
    let _guard=lifecycle::lock(v,id)?;
    check_compass_locked(v,id)
}
pub(super) fn check(v: &Vault, id: &str) -> Result<Value> {
    let _guard=lifecycle::lock(v,id)?;
    let mut row=refresh(v,id,false)?;
    if row["compass_saved"]==true{
        match check_compass_locked(v,id){
            Ok(updated)=>row=updated,
            Err(e)=>{
                row=status(v,id)?.ok_or(MISSING)?;
                row["compassCheck"]=json!({"status":"error","verified":false,"reason":e});
            }
        }
    }else{
        row["compassCheck"]=json!({"status":"not_configured","verified":false});
    }
    row["workbenchCheck"]=json!({"status":"ok","verified":true});
    Ok(row)
}
pub(super) fn relogin(v: &Vault, id: &str) -> Result<Value> {
    let _guard=lifecycle::lock(v,id)?;
    refresh(v, id, true)
}
fn refresh(v: &Vault, id: &str, login: bool) -> Result<Value> {
    let old = read(v, id)?.ok_or(MISSING)?;
    if login && old.user.is_empty() {
        return Err("session_new_required");
    }
    let prev = known_profile(v, &old)?;
    let stage = if login || prev.is_none() {
        Some(stage(v)?)
    } else {
        None
    };
    let profile = stage
        .as_ref()
        .map(|t| t.path())
        .or(prev.as_deref())
        .ok_or(PROFILE_INVALID)?;
    let candidate = run(if login {
        Request {
            exclude: None,
            profile,
            shop: &old.shop,
            user: &old.user,
            password: &old.password,
            cookies: "",
            timeout: 600,
        }
    } else {
        Request {
            exclude: None,
            profile,
            shop: &old.shop,
            user: "",
            password: "",
            cookies: &old.cookies,
            timeout: 90,
        }
    });
    let note_failure=|e|->Result<()>{
        if !login {lifecycle::read(v,id)?.check_failed(v,id,&json!({"reason":e}))?;}
        Ok(())
    };
    let mut next=match candidate{Ok(s)=>s,Err(e)=>{note_failure(e)?;return Err(e)}};
    if next.shop!=old.shop || (!old.account.is_empty() && old.account!=next.account){note_failure(WRONG)?;return Err(WRONG)}
    attach(&mut next, profile)?;
    next.user.clone_from(&old.user);
    next.password.clone_from(&old.password);
    if let Some(mut current) = read(v, id)? {
        if current.profile != old.profile || current.verified_at != old.verified_at {
            return Err(CONFLICT);
        }
        next.compass = current.compass.take();
    }
    let sid=match identity(&next,false){Ok(s)=>s,Err(e)=>{note_failure(e)?;return Err(e)}};
    lifecycle::atomic(v,||{
        save(v,id,&next,Some(&old))?;
        lifecycle::read(v,id)?.authorized(v,id,false,&sid,login)
    })?;
    if let Some(dir) = stage {
        let _ = dir.keep();
        if let Some(previous) = prev {
            let _ = fs::remove_dir_all(previous);
        }
    }
    status(v,id)?.ok_or(MISSING)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn piped_input_is_scoped_and_bounded() {
        let email = r#"{"user":" demo@example.invalid ","password":" 含空格 "}"#;
        let c = read_client(email.as_bytes()).unwrap();
        assert_eq!(c.user, "demo@example.invalid");
        assert_eq!(c.password, " 含空格 ");
        assert!(read_client(br#"{"user":"13000000000","password":""}"#.as_slice()).is_ok());
        for bad in [
            r#"{"user":"demo@example.invalid","password":""}"#,
            r#"{"user":"13000000000","password":"x"}"#,
            r#"{"user":"13000000000","password":"","url":"test"}"#,
            "{}",
            "",
            "{",
        ] {
            assert!(read_client(bad.as_bytes()).is_err());
        }
        assert!(read_client(vec![32; 8193].as_slice()).is_err());
    }
    fn sample(shop: &str) -> Session {
        Session {
            compass: None,
            shop: shop.into(),
            profile: None,
            stamp: None,
            account: "demo".into(),
            user: "demo@example.invalid".into(),
            password: "synthetic-password".into(),
            cookies: "fixture-only-cookie-value".into(),
            verified_at: 12,
        }
    }
    #[test]
    fn compass_refresh_is_separate_and_fails_closed(){
        let tmp=tempfile::tempdir().unwrap();
        let v=user_vault::open(tmp.path().join("vault"),true).unwrap();
        let id=&lifecycle::new_key().unwrap();
        let mut original=sample("fixture");
        original.compass=Some(Box::new(sample("fixture")));
        save(&v,id,&original,None).unwrap();
        lifecycle::read(&v,id).unwrap().authorized(&v,id,false,"12345",true).unwrap();
        let candidate=||{let mut s=sample("fixture");s.verified_at=now().unwrap();s};
        assert_eq!(commit_compass(&v,id,&original,candidate(),"99999"),Err(WRONG));
        let retained=read(&v,id).unwrap().unwrap();
        assert_eq!(retained.compass.as_ref().unwrap().verified_at,12);
        lifecycle::read(&v,id).unwrap().scope_failed(&v,id,true,&json!({"reason":"session_not_restored"})).unwrap();
        let h=lifecycle::read(&v,id).unwrap();
        assert!(h.allow(false).is_ok());
        assert_eq!(h.allow(true),Err("login_required"));
        commit_compass(&v,id,&original,candidate(),"12345").unwrap();
        let fresh=read(&v,id).unwrap().unwrap();
        assert_eq!(fresh.verified_at,12);
        assert!(fresh.compass.as_ref().unwrap().verified_at>12);
        assert!(lifecycle::read(&v,id).unwrap().allow(true).is_ok());
        assert_eq!(commit_compass(&v,id,&original,candidate(),"12345"),Err(CONFLICT));
    }
    #[test]
    fn restart_check_conflict_and_removal() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("private");
        let pass = b"synthetic-test-only-phrase";
        let id = "b".repeat(64);
        let v = Vault::open(root.clone(), pass, true).unwrap();
        assert!(list(&v).unwrap().is_empty());
        save(&v, &id, &sample("test"), None).unwrap();
        drop(v);
        let bytes = fs::read(root.join("accounts.db")).unwrap();
        for marker in [
            "fixture-only-cookie-value",
            "demo@example.invalid",
            "synthetic-password",
        ] {
            assert!(!bytes.windows(marker.len()).any(|b| b == marker.as_bytes()));
        }
        let v = Vault::open(root, pass, false).unwrap();
        let row = read(&v, &id).unwrap().unwrap();
        assert_eq!(row.cookies, "fixture-only-cookie-value");
        let summary = v.list(None).unwrap().to_string();
        assert!(
            !summary.contains("demo@example.invalid") && !summary.contains("synthetic-password")
        );
        assert!(
            summary.contains("session_checked") && !summary.contains("fixture-only-cookie-value")
        );
        assert_eq!(save(&v, &id, &sample("different"), Some(&row)), Err(WRONG));
        let mut next = sample("test");
        next.verified_at += 1;
        save(&v, &id, &next, Some(&row)).unwrap();
        assert_eq!(save(&v, &id, &next, Some(&row)), Err(CONFLICT));
        remove(&v, &id).unwrap();
        assert!(list(&v).unwrap().is_empty());
        assert_eq!(save(&v, &id, &next, Some(&next)), Err(CONFLICT));
    }
}

#[cfg(test)]
#[test]
fn embedded_workers_resolve_platform_modules_without_a_session() {
    // Exercise the same Node entry points as the binary. Empty credentials stop before HTTP.
    for entry in [
        worker!("douyin", "workbench-entry.mjs"),
        worker!("compass", "compass.mjs"),
        worker!("kuaishou", "kuaishou-entry.mjs"),
        worker!("pinduoduo", "pdd-entry.mjs"),
    ] {
        let job = json!({"action":"get","transport":"http","cookies":"[]",
            "shop":"测试店","shopId":"1234","selection":[],"httpSession":[]});
        let raw = invoke_worker(job, entry).unwrap();
        let response: Value = serde_json::from_slice(&raw).unwrap();
        assert_eq!(response["verified"], false, "{}", entry.0);
        assert_ne!(response["reason"], "browser", "{}", entry.0);
    }
}
