//! Pinduoduo owns a separate user vault. Existing shop registrations are
//! references to managed, platform-specific browser profiles, never copied secrets.
mod session;
use super::*;
use crate::args::{ChatScope, PddCommand};
use chrono::NaiveDate;
use std::{collections::HashSet, io::Read};

const NO_LOGIN: &str = "pdd_login_required";
const BAD_REG: &str = "pdd_registration_invalid";
const INPUT: &str = "pdd_invalid_input";
const BUSY: &str = "pdd_busy";
const EXTERNAL: &str = "pdd_external";
const ENTRY: (&str, &str) = worker!("pinduoduo", "pdd-entry.mjs");
const CATALOG: &str = include_str!("../../packages/pinduoduo/pdd-catalog.json");

fn vault_root() -> Result<PathBuf> {
    Ok(crate::runtime::data()?.join("pdd-user-v1"))
}
#[cfg(windows)]
fn registry() -> Result<PathBuf> {
    let root = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or(BAD_REG)?;
    Ok(root.join("OmniShop-CLI-Open"))
}

#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(super) struct Form {
    #[serde(default)]
    pub(super) shop: String,
    pub(super) user: String,
    password: String,
}
impl Drop for Form {
    fn drop(&mut self) {
        self.user.zeroize();
        self.password.zeroize();
    }
}
fn decode_form(stream: impl Read) -> Result<Form> {
    let mut bytes = Zeroizing::new(Vec::new());
    stream
        .take(8193)
        .read_to_end(&mut bytes)
        .map_err(|_| INPUT)?;
    if bytes.len() > 8192 {
        return Err(INPUT);
    }
    let mut f: Form = serde_json::from_slice(&bytes).map_err(|_| INPUT)?;
    f.user = f.user.trim().into();
    f.shop = f.shop.trim().into();
    if f.shop.chars().count() > 128
        || f.shop.chars().any(char::is_control)
        || f.user.is_empty()
        || f.user.len() > 254
        || f.user.chars().any(|c| c.is_control() || c.is_whitespace())
        || f.password.is_empty()
        || f.password.len() > 512
        || f.password.chars().any(char::is_control)
    {
        return Err(INPUT);
    }
    Ok(f)
}
pub(super) fn form_from_pipe() -> Result<Form> {
    let stdin = std::io::stdin();
    if !storage::stdin_is_pipe() {
        return Err(INPUT);
    }
    decode_form(stdin.lock())
}

#[derive(Serialize, Deserialize)]
struct Record {
    shop: String,
    mall_id: String,
    profile: String,
    stamp: ProfileStamp,
    verified_at: u64,
    form: Form,
}
impl Record {
    fn path(&self, v: &Vault) -> Result<PathBuf> {
        if !safe_profile(&self.profile) {
            return Err(PROFILE_INVALID);
        }
        let p = v.0.join(&self.profile);
        if ProfileStamp::inspect(&p)? != self.stamp {
            return Err(PROFILE_INVALID);
        }
        Ok(p)
    }
    fn summary(&self, key: &str) -> Value {
        json!({"platform":"pinduoduo","binding":key,"shop":self.shop,"shopId":self.mall_id,
        "session":true,"browser":"saved","source":"local","verified_at":self.verified_at,"accountHint":lifecycle::hint(&self.form.user),"hasPassword":!self.form.password.is_empty()})
    }
}
fn table(v: &Vault) -> Result<bool> {
    Ok(v.1
        .query(
            c"SELECT 1 FROM sqlite_master WHERE type='table' AND name='pdd_sessions'",
            &[],
        )?
        .is_some())
}
fn read(v: &Vault, key: &str) -> Result<Record> {
    if !valid_key(key) || !table(v)? {
        return Err(MISSING);
    }
    let b =
        v.1.query(
            c"SELECT data FROM pdd_sessions WHERE id=?1",
            &[key.as_bytes()],
        )?
        .ok_or(MISSING)?;
    serde_json::from_slice(&b).map_err(|_| IO)
}
fn save(v: &Vault, key: &str, next: &Record, previous: Option<&Record>) -> Result<()> {
    if !valid_key(key) || !valid_name(&next.shop) || !valid_id(&next.mall_id) {
        return Err(UNKNOWN);
    }
    next.path(v)?;
    let b = Zeroizing::new(serde_json::to_vec(next).map_err(|_| IO)?);
    if let Some(old) = previous {
        if next.mall_id != old.mall_id || next.shop != old.shop {
            return Err(WRONG);
        }
        let before = Zeroizing::new(serde_json::to_vec(old).map_err(|_| IO)?);
        v.1.query(
            c"UPDATE pdd_sessions SET data=?1 WHERE id=?2 AND data=?3",
            &[&b, key.as_bytes(), &before],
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
        // The old unique mall/name indexes prevented independent employee bindings.
        if table(v)? {
            let mut last=String::new();
            while let Some(row)=v.1.query(c"SELECT id FROM pdd_sessions WHERE id>?1 ORDER BY id LIMIT 1",&[last.as_bytes()])?{
                last=std::str::from_utf8(&row).map_err(|_|IO)?.to_owned();
                let existing=read(v,&last)?;
                if existing.profile==next.profile || (existing.mall_id==next.mall_id && existing.form.user.eq_ignore_ascii_case(&next.form.user)){
                    return Err("pdd_shop_exists")
                }
            }
        }
        // Migration runs only within the login transaction. Old bindings keep their original IDs.
        if v.1.query(c"SELECT 1 FROM pragma_index_list('pdd_sessions') WHERE origin='u'",&[])?.is_some(){
            v.1.query(c"ALTER TABLE pdd_sessions RENAME TO pdd_sessions_legacy",&[])?;
            v.1.query(c"CREATE TABLE pdd_sessions(id BLOB PRIMARY KEY,mall BLOB NOT NULL,shop BLOB NOT NULL,data BLOB NOT NULL) WITHOUT ROWID",&[])?;
            v.1.query(c"INSERT INTO pdd_sessions SELECT id,mall,shop,data FROM pdd_sessions_legacy",&[])?;
            v.1.query(c"DROP TABLE pdd_sessions_legacy",&[])?;
        }else{
            v.1.query(c"CREATE TABLE IF NOT EXISTS pdd_sessions(id BLOB PRIMARY KEY,mall BLOB NOT NULL,shop BLOB NOT NULL,data BLOB NOT NULL) WITHOUT ROWID",&[])?;
        }
        v.1.query(
            c"INSERT OR IGNORE INTO pdd_sessions(id,mall,shop,data) VALUES(?1,?2,?3,?4)",
            &[
                key.as_bytes(),
                next.mall_id.as_bytes(),
                next.shop.as_bytes(),
                &b,
            ],
        )?;
        if v.1
            .query(c"SELECT changes()", &[])?
            .as_deref()
            .map(Vec::as_slice)
            != Some(b"1")
        {
            return Err("pdd_shop_exists");
        }
    }
    Ok(())
}
fn valid_name(s: &str) -> bool {
    !s.is_empty() && s.trim() == s && s.chars().count() <= 128 && !s.chars().any(char::is_control)
}
fn valid_id(s: &str) -> bool {
    (2..=20).contains(&s.len()) && !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit())
}

struct Shop {
    name: String,
    key: String,
    summary: Value,
    external: Option<(PathBuf, &'static str)>,
}
fn registrations(root: &Path) -> Result<Vec<Shop>> {
    let path = root.join("shops.json");
    if !path.try_exists().map_err(|_| BAD_REG)? {
        return Ok(vec![]);
    }
    regular(root, true)?;
    regular(&path, false)?;
    if path.metadata().map_err(|_| BAD_REG)?.len() > 4 * 1024 * 1024 {
        return Err(BAD_REG);
    }
    let bytes = Zeroizing::new(fs::read(path).map_err(|_| BAD_REG)?);
    let data: Value = serde_json::from_slice(&bytes).map_err(|_| BAD_REG)?;
    if data["version"] != 1 {
        return Err(BAD_REG);
    }
    let mut shops = vec![];
    let mut ids = HashSet::new();
    for item in data["shops"].as_array().ok_or(BAD_REG)? {
        if item["platform"] != "pinduoduo" {
            continue;
        }
        let shop = item["shop"]
            .as_str()
            .filter(|s| valid_name(s))
            .ok_or(BAD_REG)?;
        // Only the managed registration layout is accepted, never an arbitrary browser path.
        if !item["profileDir"].is_null() || item["sessionId"].is_null() {
            continue;
        }
        let id = item["sessionId"]
            .as_str()
            .filter(|s| {
                s.starts_with("pinduoduo-")
                    && (16..=96).contains(&s.len())
                    && s.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
            })
            .ok_or(BAD_REG)?;
        if !ids.insert(id.to_ascii_lowercase()) {
            return Err(BAD_REG);
        }
        let browser = item["browser"].as_str().unwrap_or("").to_ascii_lowercase();
        let channel = if browser.ends_with("msedge.exe") {
            "msedge"
        } else if browser.contains("ms-playwright") || browser.is_empty() {
            "chromium"
        } else if browser.ends_with("chrome.exe") {
            "chrome"
        } else {
            continue;
        };
        let profile = root.join("registered-sessions").join(id).join("chromium");
        let key = format!(
            "{:x}",
            Sha256::digest(format!("pdd:registered:{id}:{shop}").as_bytes())
        );
        let ready = profile.join("Default").is_dir() && profile.join("Local State").is_file();
        let summary = json!({"platform":"pinduoduo","shop":shop,"binding":key,"source":"registered","session":ready,
            "browser":if ready{"registered"}else{"missing"},"confirmedAt":item["confirmedAt"]});
        shops.push(Shop {
            name: shop.into(),
            key,
            summary,
            external: Some((profile, channel)),
        });
    }
    Ok(shops)
}
// Remember only the verified identity for an external registration. A matching
// shop name on a different mall ID is not sufficient on subsequent runs.
fn pins(v: &Vault) -> Result<std::collections::HashMap<String, (String, u64)>> {
    let mut out = std::collections::HashMap::new();
    if v.1
        .query(
            c"SELECT 1 FROM sqlite_master WHERE type='table' AND name='pdd_checks'",
            &[],
        )?
        .is_none()
    {
        return Ok(out);
    }
    let mut last = String::new();
    while let Some(row) = v.1.query(
        c"SELECT id FROM pdd_checks WHERE id>?1 ORDER BY id LIMIT 1",
        &[last.as_bytes()],
    )? {
        let k = std::str::from_utf8(&row).map_err(|_| IO)?;
        if !valid_key(k) {
            return Err(IO);
        }
        let data =
            v.1.query(
                c"SELECT result FROM pdd_checks WHERE id=?1",
                &[k.as_bytes()],
            )?
            .ok_or(IO)?;
        let entry: (String, u64) = serde_json::from_slice(&data).map_err(|_| IO)?;
        if !valid_id(&entry.0) {
            return Err(IO);
        }
        out.insert(k.into(), entry);
        last = k.into()
    }
    Ok(out)
}
fn remember(v: &Vault, key: &str, mall: &str, t: u64) -> Result<()> {
    if !valid_key(key) || !valid_id(mall) {
        return Err(UNKNOWN);
    }
    v.1.query(c"CREATE TABLE IF NOT EXISTS pdd_checks(id BLOB PRIMARY KEY,mall BLOB NOT NULL,result BLOB NOT NULL) WITHOUT ROWID",&[])?;
    let data = serde_json::to_vec(&(mall, t)).map_err(|_| IO)?;
    v.1.query(c"INSERT INTO pdd_checks(id,mall,result) VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET result=excluded.result WHERE pdd_checks.mall=excluded.mall",
        &[key.as_bytes(),mall.as_bytes(),&data])?;
    if v.1
        .query(c"SELECT changes()", &[])?
        .as_deref()
        .map(Vec::as_slice)
        != Some(b"1")
    {
        return Err(WRONG);
    }
    Ok(())
}
fn shops() -> Result<Vec<Shop>> {
    let root = vault_root()?;
    let mut out = vec![];
    let mut local = HashSet::new();
    #[cfg(windows)]
    let mut checked = std::collections::HashMap::new();
    if root.try_exists().map_err(|_| IO)? {
        let v = user_vault::open(root, false)?;
        #[cfg(windows)]
        { checked = pins(&v)?; }
        if table(&v)? {
            let mut last = String::new();
            while let Some(key) = v.1.query(
                c"SELECT id FROM pdd_sessions WHERE id>?1 ORDER BY id LIMIT 1",
                &[last.as_bytes()],
            )? {
                let id = std::str::from_utf8(&key).map_err(|_| IO)?;
                let r = read(&v, id)?;
                local.insert(r.shop.clone());
                out.push(Shop {
                    name: r.shop.clone(),
                    key: id.into(),
                    summary: r.summary(id),
                    external: None,
                });
                last = id.into();
            }
        }
    }
    #[cfg(windows)]
    for mut s in registrations(&registry()?)? {
        if let Some((id, t)) = checked.get(&s.key) {
            s.summary["shopId"] = json!(id);
            s.summary["verified_at"] = json!(t);
        }
        if !local.contains(&s.name) {
            out.push(s)
        }
    }
    if vault_root()?.try_exists().map_err(|_| IO)? {
        let v=user_vault::open(vault_root()?,false)?;
        for shop in &mut out {
            let ready=shop.summary["shopId"].as_str().is_some_and(|id| session::load(&v,&shop.key,id).is_ok());
            lifecycle::read(&v,&shop.key)?.show(&mut shop.summary,ready);
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}
fn select<'a>(
    rows: &'a [Shop],
    names: &[String],
    key: Option<&str>,
    all: bool,
) -> Result<Vec<&'a Shop>> {
    if u8::from(!names.is_empty()) + u8::from(key.is_some()) + u8::from(all) != 1 {
        return Err("shop_selector_required");
    }
    for name in names {
        if !rows.iter().any(|r| &r.name == name) {
            return Err("shop_not_found");
        }
    }
    let mut selected = vec![];
    let mut seen = HashSet::new();
    for s in rows {
        if all || names.contains(&s.name) || Some(s.key.as_str()) == key {
            if !seen.insert(&s.name) {
                return Err("shop_ambiguous");
            }
            selected.push(s);
        }
    }
    if selected.is_empty() {
        return Err(if all { NO_LOGIN } else { "shop_not_found" });
    }
    Ok(selected)
}

// Synchronize with the existing collector and respect its cooldown. Never open
// credentials.json or take a profile path from CLI arguments or a form.
fn lock(path: &Path) -> Result<File> {
    if path.try_exists().map_err(|_| BUSY)? {
        regular(path, false)?
    }
    let f = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|_| BUSY)?;
    f.try_lock().map_err(|_| BUSY)?;
    Ok(f)
}
fn gate(shop: &str) -> Result<(File, PathBuf)> {
    let root = vault_root()?.with_file_name("pdd-guard-v1");
    fs::create_dir_all(&root).map_err(|_| BUSY)?;
    regular(&root, true)?;
    let name = format!("{:x}", Sha256::digest(shop.as_bytes()));
    let lock = lock(&root.join(format!("{name}.lock")))?;
    let until = root.join(format!("{name}.until"));
    if until.try_exists().map_err(|_| BUSY)? {
        let t = fs::read_to_string(&until)
            .map_err(|_| BUSY)?
            .parse::<u64>()
            .map_err(|_| BUSY)?;
        if now()? < t {
            return Err("pdd_cooldown");
        }
    }
    #[cfg(windows)]
    let legacy = registry()?
        .join("pdd-read-guard")
        .join(format!("{name}.json"));
    #[cfg(windows)]
    if legacy.try_exists().map_err(|_| BUSY)? {
        let guard: Value =
            serde_json::from_slice(&fs::read(legacy).map_err(|_| BUSY)?).map_err(|_| BUSY)?;
        let ms = chrono::Utc::now().timestamp_millis();
        if guard["until"]
            .as_object()
            .is_some_and(|o| o.values().any(|v| v.as_i64().is_some_and(|t| t > ms)))
        {
            return Err("pdd_cooldown");
        }
    }
    Ok((lock, until))
}

fn invoke(req: impl Serialize) -> Result<Value> {
    let raw = douyin::invoke_bounded(req, ENTRY, 2 * 1024 * 1024)?;
    serde_json::from_slice(&raw).map_err(|_| "invalid_response")
}
fn error(v: &Value) -> &'static str {
    match v["reason"].as_str().unwrap_or_default() {
        "wrong_shop" | "identity_changed" => WRONG,
        "login_required" => NO_LOGIN,
        "window_interrupted" => "pdd_interrupted",
        "profile_busy" => BUSY,
        "browser" => "pdd_browser",
        "form" => "pdd_form",
        "login_timeout" => "login_timeout",
        "invalid_credentials" => INPUT,
        "verification_required" | "risk_controlled" => "pdd_verification",
        "permission_denied" => "pdd_permission",
        "rate_limited" => "rate_limited",
        "network_error" => "pdd_network",
        _ => UNKNOWN,
    }
}
fn validate(v: &Value, name: Option<&str>, mall: Option<&str>) -> Result<(String, String)> {
    if v["verified"] != true {
        return Err(error(v));
    }
    let shop = v["before"]["name"]
        .as_str()
        .filter(|s| valid_name(s))
        .ok_or(UNKNOWN)?;
    let id = v["before"]["id"]
        .as_str()
        .filter(|s| valid_id(s))
        .ok_or(UNKNOWN)?;
    if name.is_some_and(|n| n != shop) || mall.is_some_and(|m| m != id) || v["before"] != v["after"]
    {
        return Err(WRONG);
    }
    Ok((shop.into(), id.into()))
}
pub(super) fn login(
    name: Option<&str>,
    client: bool,
    timeout: u64,
    key: Option<&str>,
) -> Result<Value> {
    let input = if client {
        form_from_pipe()?
    } else if key.is_none() && std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        let (user,password) = console::account_password(Platform::Pinduoduo)?;
        Form { shop: name.unwrap_or_default().to_owned(), user, password }
    } else {
        Form {
            shop: name.unwrap_or_default().to_owned(),
            user: String::new(),
            password: String::new(),
        }
    };
    let v = user_vault::open(vault_root()?, key.is_none())?;
    let _binding=key.map(|k|lifecycle::lock(&v,k)).transpose()?;
    let old = key.map(|id| read(&v, id)).transpose()?;
    let form = old.as_ref().map(|r| &r.form).unwrap_or(&input);
    let expect = old
        .as_ref()
        .map(|r| r.shop.as_str())
        .or_else(|| (!input.shop.is_empty()).then_some(input.shop.as_str()));
    let mall = old.as_ref().map(|r| r.mall_id.as_str());
    let prior = old.as_ref().map(|r| r.path(&v)).transpose()?;
    let _lock = prior
        .as_ref()
        .map(|p| lock(&p.join(".pdd.lock")))
        .transpose()?;
    let dir = douyin::stage(&v)?;
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Job<'a> {
        action: &'static str,
        profile: &'a Path,
        shop: Option<&'a str>,
        shop_id: Option<&'a str>,
        credentials: &'a Form,
        timeout: u64,
    }
    let mut result = invoke(Job {
        action: "login",
        profile: dir.path(),
        // Only a verified, stored binding can drive automatic selection.
        shop: old.as_ref().map(|r| r.shop.as_str()),
        shop_id: mall,
        credentials: form,
        timeout,
    })?;
    let (shop, mall_id) = validate(&result, expect, mall)?;
    let stamp = ProfileStamp::inspect(dir.path())?;
    let profile = dir
        .path()
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or(PROFILE_INVALID)?
        .to_owned();
    let next = Record {
        form: Form {
            shop: shop.clone(),
            user: form.user.clone(),
            password: form.password.clone(),
        },
        shop,
        mall_id,
        profile,
        stamp,
        verified_at: now()?,
    };
    let mut random = [0; 32];
    getrandom::fill(&mut random).map_err(|_| IO)?;
    let id = key
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{:x}", Sha256::digest(random)));
    lifecycle::atomic(&v,||{
        save(&v, &id, &next, old.as_ref())?;
        session::store(&v, &id, &next.mall_id, &mut result)?;
        lifecycle::read(&v,&id)?.authorized(&v,&id,false,&next.mall_id,true)
    })?;
    let _ = dir.keep();
    drop(_lock);
    if let Some(old_dir) = prior {
        if old
            .as_ref()
            .is_some_and(|r| r.path(&v).as_ref().ok() == Some(&old_dir))
        {
            let _ = fs::remove_dir_all(old_dir);
        }
    }
    let mut summary = next.summary(&id);
    lifecycle::read(&v,&id)?.show(&mut summary,true);
    Ok(summary)
}

fn remove(key: &str) -> Result<Value> {
    let v = user_vault::open(vault_root()?, false)?;
    let _binding=lifecycle::lock(&v,key)?;
    let old = read(&v, key)?;
    let path = old.path(&v)?;
    let _gate = gate(&old.shop)?;
    let guard = lock(&path.join(".pdd.lock"))?;
    let current = read(&v, key)?;
    if current.profile != old.profile {
        return Err(CONFLICT);
    }
    drop(guard);
    fs::remove_dir_all(old.path(&v)?).map_err(|_| "revoked_profile_busy")?;
    lifecycle::atomic(&v,||{
        session::forget(&v,key)?;
        v.1.query(c"DELETE FROM pdd_sessions WHERE id=?1", &[key.as_bytes()])?;
        lifecycle::remove(&v,key)
    })?;
    Ok(json!({"removed":true,"platform":"pinduoduo"}))
}

fn guidance(code: &str) -> &'static str {
    match code{
        "pdd_http_session_required" => "此店尚无独立 HTTP 会话，请运行 omnishop.exe pdd check --shop 店铺全名。",
        "http_staff_id_required" => "HTTP 聊天按客服筛选需填写客服编号。",
        "verification_required" => "请运行 omnishop.exe pdd check --binding 绑定编号，完成平台验证后再查询。",
        "session_ttl_expired" => "本地会话已到 24 小时上限，请先复验登录。",
        "login_required" => "请运行 omnishop.exe pdd relogin --binding 绑定编号 重新登录。",
        "rate_limited" => "平台提示操作频繁，已停止本轮查询，请遵循页面提示。",
        "pdd_cooldown" => "店铺仍在本地冷却期内，本次未请求平台。",
        "platform_rejected" => "平台拒绝了请求，具体原因未明确。请核对 failure 和业务码。",
        "parameter_error" => "平台提示参数有误，请核对该接口的日期、筛选条件和分页。",
        "network_error" => "未能完成 HTTP 请求，请检查网络连接。",
        "invalid_response" => "没有收到可解析的业务数据，请检查 failure。",
        "risk_controlled" => "平台限制了当前查询，请在商家后台检查提示。",
        "online_required" => "平台要求客服上线，工具没有改变接待状态。",
        "permission_denied" => "平台拒绝访问，请核对当前账号的板块权限。",
        "wrong_shop" | "identity_mismatch" | "shop_identity_unverified" | "chat_mismatch" =>
            "店铺或会话未通过核对，已舍弃本次结果。",
        "invoice_not_found" => "所选申请日内未找到该订单的待开票记录，请核对订单和日期。",
        "session_not_found" => "当前店铺、日期和列表页中没有该会话，请核对页码、每页条数及客服筛选。",
        "window_interrupted" | "browser_not_visible" => "窗口关闭或不可见，本轮已停止。",
        "staff_not_found" | "staff_ambiguous" => "无法唯一匹配客服，请核对页面显示的完整客服账号。",
        "date_unavailable" | "date_unverified" | "no_data" => "页面没有可核对的目标日期数据，未填零。",
        "invalid_offset" => "续读位置超出已取得的消息范围，请核对 nextOffset。",
        _ => "页面或结果未通过核对，请检查 reason 字段。"
    }
}
fn cooldown_seconds(result: &Value) -> Option<u64> {
    // An ambiguous refusal still warrants a pause. Never attribute our local
    // minimum to the platform or replace a longer explicit wait with it.
    let wait = result["retryAfterSeconds"].as_u64().unwrap_or(0);
    let guarded = result["reason"] == "rate_limited"
        || matches!(result["businessCode"].as_u64(), Some(40002 | 54001))
        || result["failure"]["signals"].as_array()
            .is_some_and(|signals| signals.iter().any(|s| s == "frequency" || s == "http_429"));
    (guarded || wait > 0).then_some(wait.max(60))
}
fn run(s: &Shop, mut req: Value) -> Result<Value> {
    if req["action"]!="check" {
        let (_lock,until)=gate(&s.name)?;
        let mut result=session::send(s,&mut req)?;
        if let Some(code)=result["reason"].as_str() {
            result["message"]=json!(guidance(code));
        }
        if let Some(seconds) = cooldown_seconds(&result) {
            fs::write(until,now()?.saturating_add(seconds).to_string()).map_err(|_| BUSY)?;
            result["cooldownSeconds"] = json!(seconds);
        }
        return Ok(result);
    }
    req["transport"]=json!("login");
    let (_gate, until) = gate(&s.name)?;
    let v=user_vault::open(vault_root()?,s.external.is_some())?;
    let _binding=lifecycle::lock(&v,&s.key)?;
    let (profile, channel, mall, guard) = if let Some((p, channel)) = &s.external {
        let parent = p.parent().ok_or(PROFILE_INVALID)?;
        regular(parent.parent().ok_or(PROFILE_INVALID)?, true)?;
        regular(parent, true)?;
        ProfileStamp::inspect(p)?;
        (
            p.clone(),
            *channel,
            s.summary["shopId"].as_str().map(str::to_owned),
            lock(&parent.join("client.lock"))?,
        )
    } else {
        let v = user_vault::open(vault_root()?, false)?;
        let r = read(&v, &s.key)?;
        if r.shop != s.name {
            return Err(WRONG);
        }
        let path = r.path(&v)?;
        let lock = lock(&path.join(".pdd.lock"))?;
        (path, "chromium", Some(r.mall_id), lock)
    };
    req["profile"] = json!(profile);
    req["channel"] = json!(channel);
    req["registered"] = json!(s.external.is_some());
    req["shop"] = json!(s.name);
    req["shopId"] = json!(mall);
    let date = req["date"].clone();
    let action = req["action"].clone();
    let mut result = invoke(&req)?;
    let _profile_guard=guard;
    if let Some(code) = result["reason"].as_str() {
        result["message"] = json!(guidance(code));
    }
    if result["reason"] == "rate_limited" {
        let seconds = result["retryAfterSeconds"].as_u64().unwrap_or(60).max(60);
        fs::write(until, now()?.saturating_add(seconds).to_string()).map_err(|_| BUSY)?;
    }
    if result["verified"] != true {
        lifecycle::read(&v,&s.key)?.check_failed(&v,&s.key,&result)?;
        return Ok(json!({"target":s.name,"verified":false,"complete":false,
            "reason":result["reason"],"message":result["message"],"retryAfterSeconds":result["retryAfterSeconds"]}));
    }
    let (_, id) = validate(&result, Some(&s.name), mall.as_deref())?;
    if result["action"] != action || result["date"] != date || result["target"] != s.name {
        return Err(WRONG);
    }
    if action != "check" {return Err(UNKNOWN)}
    {
        let saved_at=now()?;
        lifecycle::atomic(&v,||{
        if s.external.is_some() {
            remember(&v, &s.key, &id, saved_at)?;
        } else {
            let before = read(&v, &s.key)?;
            let mut next = read(&v, &s.key)?;
            if next.path(&v)? != profile || before.profile != next.profile {
                return Err(CONFLICT);
            }
            next.verified_at = saved_at;
            save(&v, &s.key, &next, Some(&before))?;
        }
        session::store(&v,&s.key,&id,&mut result)?;
        lifecycle::read(&v,&s.key)?.authorized(&v,&s.key,false,&id,false)
        })?;
        let mut row = s.summary.clone();
        row["verified_at"] = json!(saved_at);
        lifecycle::read(&v,&s.key)?.show(&mut row,true);
        row["shopId"] = json!(id);
        row["browser"] = json!("session_checked");
        row["verified"] = json!(true);
        Ok(row)
    }
}

fn targets(words: &[String]) -> Result<Vec<String>> {
    let items: Vec<Value> = serde_json::from_str(CATALOG).map_err(|_| "invalid_catalog")?;
    let mut out = vec![];
    for word in words {
        let key = word.trim().strip_prefix("pdd.").unwrap_or(word.trim());
        let aliases: &[&str] = match key {
            "all" | "全部" if words.len() == 1 => {
                return items
                    .iter()
                    .map(|r| {
                        r["key"]
                            .as_str()
                            .map(str::to_owned)
                            .ok_or("invalid_catalog")
                    })
                    .collect()
            }
            "daily" | "日报" => &[
                "trade", "quality", "service", "score", "stars", "dsr", "returns",
            ],
            "daily.return_applications"
            | "return_applications"
            | "退货退款申请"
            | "退款退货申请" => &["returns"],
            "invoices.list" => &["invoices"],
            "invoices.pending" => &["pending"],
            "daily.trade" => &["trade"],
            "daily.quality" | "daily.quality_trend" => &["quality"],
            "daily.score" => &["score"],
            "daily.star" => &["stars"],
            "daily.review" => &["dsr"],
            "daily.customer" | "daily.customer_trend" => &["service"],
            "customer" | "客服" | "多多客服" => &["overview", "staff", "history"],
            "packages" | "包裹" => &["parcels"],
            "agents" => &["staff"],
            _ => &[key],
        };
        for alias in aliases {
            let id = items
                .iter()
                .find(|r| r["key"] == *alias || r["name"] == *alias)
                .and_then(|r| r["key"].as_str())
                .ok_or("pdd_invalid_target")?
                .to_owned();
            if !out.contains(&id) {
                out.push(id)
            }
        }
    }
    if out.is_empty() {
        return Err("pdd_invalid_target");
    }
    Ok(out)
}
fn day(date: Option<NaiveDate>) -> Result<NaiveDate> {
    let yesterday = crate::model::yesterday();
    let d = date.unwrap_or(yesterday);
    if d > yesterday.succ_opt().ok_or("pdd_date")? {
        return Err("pdd_date");
    }
    Ok(d)
}
fn write_result(
    tmp: Option<tempfile::NamedTempFile>,
    path: Option<&Path>,
    report: Value,
) -> Result<Value> {
    if let (Some(mut tmp), Some(path)) = (tmp, path) {
        if report["verified"] == true {
            serde_json::to_writer_pretty(tmp.as_file_mut(), &report)
                .map_err(|_| "output_failed")?;
            tmp.as_file().sync_all().map_err(|_| "output_failed")?;
            tmp.persist_noclobber(path).map_err(|_| "output_failed")?;
        }
    }
    Ok(report)
}
fn chat(rows: &[Shop], key: Option<&str>, scope: &ChatScope, mut req: Value) -> Result<Value> {
    let selected = select(rows, scope.shop.as_slice(), key, false)?;
    req["date"] = json!(day(scope.date)?);
    let path = scope.output.as_deref();
    let tmp = path.map(compass::prepare_output).transpose()?;
    let report = run(selected[0], req)?;
    if report["verified"] == true && !report["sessions"].is_array() {
        return Err(UNKNOWN);
    }
    write_result(tmp, path, report)
}
pub(super) fn execute(cmd: &PddCommand, key: Option<&str>) -> Result<Value> {
    let transport="http";
    use PddCommand::*;
    match cmd {
        List { .. } | Shops | Login { .. } if key.is_some() => return Err("invalid_arguments"),
        List { section } => {
            let mut items: Vec<Value> =
                serde_json::from_str(CATALOG).map_err(|_| "invalid_catalog")?;
            if let Some(word) = section {
                let keys = targets(std::slice::from_ref(word))?;
                items.retain(|e| {
                    e["key"]
                        .as_str()
                        .is_some_and(|s| keys.iter().any(|k| s == k))
                });
            }
            return Ok(
                json!({"platform":"pinduoduo","transport":transport,"endpoint_count":items.len(),
                "endpoints":items,"groups":{"daily":["trade","quality","service","score","stars","dsr","returns"],"customer":["overview","staff","history"]},
                "chat":["sessions","session-detail","order-history"],"detail":["invoice-detail"]}),
            );
        }
        Login { shop, client_input } => return login(shop.as_deref(), *client_input, 600, None),
        Remove { confirm: false } => return Err("confirmation_required"),
        _ => (),
    }
    let rows = shops()?;
    match cmd {
        List { .. } | Login { .. } => unreachable!(),
        Shops => Ok(json!({"shops":rows.iter().map(|r|&r.summary).collect::<Vec<_>>()})),
        Relogin | Remove { .. } => {
            let k = key.ok_or(MISSING)?;
            let s = select(&rows, &[], Some(k), false)?[0];
            if s.external.is_some() {
                return Err(EXTERNAL);
            }
            if matches!(cmd, Relogin) {
                login(None, false, 600, Some(k))
            } else {
                remove(k)
            }
        }
        Check { shop } => {
            let s = select(&rows, shop.as_slice(), key, false)?[0];
            let result = run(s, json!({"action":"check"}))?;
            if result["verified"] != true {
                return Err(error(&result));
            }
            Ok(result)
        }
        Get {
            targets: words,
            shop,
            all_shops,
            date,
            limit,
            output,
        } => {
            let date = day(*date)?;
            let names = targets(words)?;
            let selected = select(&rows, shop, key, *all_shops)?;
            let path = output.as_deref();
            let tmp = path.map(compass::prepare_output).transpose()?;
            let mut results = vec![];
            let mut ids = HashSet::new();
            let mut stopped = false;
            for s in selected {
                if stopped {
                    results.push(json!({"target":s.name,"verified":false,"complete":false,"reason":"not_attempted"}));
                    continue;
                }
                let req = json!({"action":"get","date":date,"selection":names,"limit":limit});
                let r=run(s,req).unwrap_or_else(|reason|json!({"verified":false,"complete":false,"target":s.name,"reason":reason,"message":guidance(reason)}));
                if r["verified"] == true {
                    let id = r["before"]["id"].as_str().ok_or(UNKNOWN)?;
                    if !ids.insert(id.to_owned()) {
                        return Err(WRONG);
                    }
                    let data = r["endpoints"].as_array().ok_or(UNKNOWN)?;
                    if data.len() != names.len()
                        || data.iter().zip(&names).any(|(a, b)| a["key"] != b.as_str())
                    {
                        return Err(UNKNOWN);
                    }
                }
                stopped = lifecycle::stop(&r) || matches!(
                    r["reason"].as_str(),
                    Some(
                        "rate_limited"
                            | "pdd_cooldown"
                            | "platform_rejected"
                            | "parameter_error"
                            | "risk_controlled"
                            | "verification_required"
                            | "online_required"
                            | "permission_denied"
                            | "login_required"
                            | "window_interrupted"
                            | "wrong_shop"
                            | "wrong_page"
                            | "shop_identity_unverified"
                            | "browser_not_visible"
                            | "identity_mismatch"
                    )
                );
                results.push(r)
            }
            let n = results.iter().filter(|r| r["verified"] == true).count();
            let complete = results.iter().all(|r| r["complete"] == true);
            let report = json!({"platform":"pinduoduo","transport":transport,"timezone":"Asia/Shanghai","date":date,"targets":names,
                "verified":n>0,"complete":complete,"shop_count":results.len(),"verified_shops":n,"shops":results});
            write_result(tmp, path, report)
        }
        Sessions {
            filter,
            keyword,
            page_size,
            with_messages,
        } => chat(
            &rows,
            key,
            &filter.scope,
            json!({"action":"sessions","page":filter.page,"keyword":keyword,
            "size":page_size,"staff":filter.staff,"withMessages":with_messages,"offset":0}),
        ),
        SessionDetail {
            filter,
            page_size,
            conversation_id,
            offset,
        } => chat(
            &rows,
            key,
            &filter.scope,
            json!({"action":"session-detail",
            "page":filter.page,"size":page_size,"staff":filter.staff,"conversationId":conversation_id,"withMessages":true,"offset":offset}),
        ),
        InvoiceDetail { scope, order_id } => {
            let selected = select(&rows, scope.shop.as_slice(), key, false)?;
            let date = day(scope.date)?;
            let path = scope.output.as_deref();
            let tmp = path.map(compass::prepare_output).transpose()?;
            let req = json!({"action":"invoice-detail","orderId":order_id,"date":date,"limit":50});
            let report = run(selected[0], req)?;
            if report["verified"] == true {
                let entries = report["applications"].as_array().ok_or(UNKNOWN)?;
                if entries.is_empty() || entries.iter().any(|r| r["orderId"] != order_id.as_str()) {
                    return Err(WRONG);
                }
            }
            write_result(tmp, path, report)
        }
        OrderHistory {
            scope,
            order_id,
            offset,
        } => chat(
            &rows,
            key,
            scope,
            json!({"action":"order-history","orderId":order_id,
            "withMessages":true,"offset":offset}),
        ),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::args::{Cli, Command};
    use clap::Parser;

    #[test]
    fn only_pdd_reads_are_available() {
        let parse = |words: &[&str]| {
            Cli::try_parse_from(
                ["omnishop", "pdd"]
                    .into_iter()
                    .chain(words.iter().copied()),
            )
        };
        assert!(matches!(
            parse(&["sessions", "--shop", "甲店"]).unwrap().command,
            Command::Pdd(PddCommand::Sessions {
                with_messages: false,
                ..
            })
        ));
        for invalid in [
            &["sessions", "--all-shops"][..],
            &["sessions", "--shop", "甲", "--keyword", "退款"],
            &["sessions", "--shop", "甲", "--shop", "乙"],
            &["sessions", "--shop", "甲", "--page-size", "100"],
            &["login", "--password", "fake"],
            &["get", "all", "--all-shops", "--with-messages"],
            &["get", "all", "--shop", "甲", "--all-shops"],
            &["chat", "--shop", "甲", "--conversation-id", "9.5"],
            &["order-history", "--shop", "甲", "--order-id", "12345"],
            &["send", "--shop", "甲"],
        ] {
            assert!(parse(invalid).is_err(), "{invalid:?}");
        }
        let id = "98765:20261227:990000000000000007";
        assert!(parse(&["session-detail", "--shop", "甲", "--conversation-id", id]).is_ok());
        assert!(parse(&[
            "order-history",
            "--shop",
            "甲",
            "--order-id",
            "261201-123456789012345"
        ])
        .is_ok());
        assert!(parse(&["get", "orders","--shop","甲","--mode","browser"]).is_err());
        assert!(parse(&["open","--shop","甲"]).is_err());
        assert!(parse(&["get", "orders","--shop","甲","--mode","http"]).is_ok());
        let keys = targets(&["全部".into()]).unwrap();
        assert_eq!(keys.len(), 17);
        assert!(keys.iter().any(|key| key == "returns"));
        assert_eq!(
            targets(&["daily.return_applications".into(), "退款退货申请".into()]).unwrap(),
            ["returns"]
        );
        assert!(parse(&[
            "invoice-detail",
            "--shop",
            "甲",
            "--order-id",
            "261228-123456789012345"
        ])
        .is_ok());
        assert!(parse(&[
            "invoice-detail",
            "--all-shops",
            "--order-id",
            "261228-123456789012345"
        ])
        .is_err());
        assert!(!keys.contains(&"messages".to_owned()));
        assert!(targets(&["all".into(), "trade".into()]).is_err());
        assert!(targets(&["http://invalid/".into()]).is_err());
        assert_eq!(
            targets(&["交易".into(), "trade".into(), "客服".into()]).unwrap(),
            ["trade", "overview", "staff", "history"]
        );
        let cli = Cli::try_parse_from(["omnishop", "pinduoduo", "list", "交易"]).unwrap();
        assert_eq!(crate::auth::execute(&cli).unwrap()["endpoint_count"], 1);
    }

    #[test]
    fn shop_registration_has_no_paths_or_session_ids_in_output() {
        let root = tempfile::tempdir().unwrap();
        let legacy = root.path().join("shops.json");
        let id = "pinduoduo-123abc";
        let good = json!({"platform":"pinduoduo","sessionId":id,"shop":"甲","account":"test_only","browser":"chrome.exe"});
        let other = json!({"platform":"douyin","sessionId":"other","shop":"乙"});
        fs::write(
            &legacy,
            json!({"version":1,"shops":[good,other]}).to_string(),
        )
        .unwrap();
        let saved = registrations(root.path()).unwrap();
        let row = &saved[0];
        assert_eq!(saved.len(), 1);
        assert_eq!(row.name, "甲");
        assert_eq!(row.summary["session"], false);
        let summary = row.summary.to_string();
        for token in [
            "test_only",
            "pinduoduo-123abc",
            "chrome.exe",
            "registered-sessions",
        ] {
            assert!(!summary.contains(token))
        }
        assert!(select(&saved, &["乙".into()], None, false).is_err());
        assert!(select(&saved, &[], None, false).is_err());
        assert_eq!(
            select(&saved, &[], Some(&row.key), false).unwrap()[0].name,
            "甲"
        );
        fs::write(
            &legacy,
            json!({"version":1,"shops":[good,good]}).to_string(),
        )
        .unwrap();
        assert!(registrations(root.path()).is_err());
        let mut bad = good.clone();
        bad["sessionId"] = json!("pinduoduo-../other");
        fs::write(&legacy, json!({"version":1,"shops":[bad]}).to_string()).unwrap();
        assert!(registrations(root.path()).is_err());
    }
    #[test]
    fn platform_wait_and_local_cooldown_are_separate() {
        assert_eq!(cooldown_seconds(&json!({"reason":"network_error"})), None);
        assert_eq!(cooldown_seconds(&json!({"reason":"rate_limited"})), Some(60));
        assert_eq!(cooldown_seconds(&json!({"reason":"platform_rejected","businessCode":40002})), Some(60));
        assert_eq!(cooldown_seconds(&json!({"reason":"verification_required","businessCode":54001,"retryAfterSeconds":120})), Some(120));
        assert_eq!(cooldown_seconds(&json!({"reason":"permission_denied","retryAfterSeconds":3})), Some(60));
        assert_eq!(cooldown_seconds(&json!({"reason":"verification_required","failure":{"signals":["frequency"]}})), Some(60));
    }
    #[test]
    fn owner_is_checked_before_and_after() {
        let owner = json!({"name":"甲","id":"123456"});
        let mut result = json!({"verified":true,"before":owner,"after":owner});
        assert!(validate(&result, Some("甲"), Some("123456")).is_ok());
        assert_eq!(validate(&result, Some("乙"), None).unwrap_err(), WRONG);
        result["after"]["id"] = json!("987654");
        assert_eq!(validate(&result, None, None).unwrap_err(), WRONG);
        result["verified"] = json!(false);
        result["reason"] = json!("verification_required");
        assert_eq!(
            validate(&result, None, None).unwrap_err(),
            "pdd_verification"
        );
    }

    #[test]
    fn login_form_and_private_record() {
        let f =
            decode_form(r#"{"user":" mock ","password":" fixture_pwd ","shop":"甲"}"#.as_bytes())
                .unwrap();
        assert_eq!(f.user, "mock");
        assert_eq!(f.password, " fixture_pwd ");
        for bad in [
            r#"{"user":"","password":"z"}"#,
            r#"{"user":"a","password":""}"#,
            r#"{"user":"a","password":"b","url":"bad"}"#,
        ] {
            assert!(decode_form(bad.as_bytes()).is_err());
        }
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("private");
        let v = Vault::open(path.clone(), b"test-phrase-fixture", true).unwrap();
        let dir = douyin::stage(&v).unwrap();
        fs::create_dir(dir.path().join("Default")).unwrap();
        fs::write(dir.path().join("Default/Preferences"), b"{}").unwrap();
        fs::write(dir.path().join("Local State"), b"{}").unwrap();
        let id = "d".repeat(64);
        let next = Record {
            form: f,
            shop: "甲".into(),
            mall_id: "123456".into(),
            verified_at: 42,
            stamp: ProfileStamp::inspect(dir.path()).unwrap(),
            profile: dir.path().file_name().unwrap().to_str().unwrap().to_owned(),
        };
        v.1.query(c"CREATE TABLE pdd_sessions(id BLOB PRIMARY KEY,mall BLOB UNIQUE NOT NULL,shop BLOB UNIQUE NOT NULL,data BLOB NOT NULL) WITHOUT ROWID",&[]).unwrap();
        let raw=serde_json::to_vec(&next).unwrap();
        v.1.query(c"INSERT INTO pdd_sessions VALUES(?1,?2,?3,?4)",&[id.as_bytes(),next.mall_id.as_bytes(),next.shop.as_bytes(),&raw]).unwrap();
        let second=super::douyin::stage(&v).unwrap();
        fs::create_dir(second.path().join("Default")).unwrap();
        fs::write(second.path().join("Default/Preferences"),b"{}").unwrap();
        fs::write(second.path().join("Local State"),b"{}").unwrap();
        let mut employee=read(&v,&id).unwrap();
        employee.form.user="second-employee".into();
        employee.profile=second.path().file_name().unwrap().to_str().unwrap().into();
        employee.stamp=ProfileStamp::inspect(second.path()).unwrap();
        let second_id="c".repeat(64);
        lifecycle::atomic(&v,||save(&v,&second_id,&employee,None)).unwrap();
        assert_ne!(read(&v,&id).unwrap().profile,read(&v,&second_id).unwrap().profile);
        assert_eq!(
            save(&v, &"e".repeat(64), &next, None).unwrap_err(),
            "pdd_shop_exists"
        );
        let summary = next.summary(&id).to_string();
        assert!(!summary.contains("fixture_pwd") && !summary.contains("mock"));
        drop(v);
        assert!(!fs::read(path.join("accounts.db"))
            .unwrap()
            .windows(11)
            .any(|b| b == b"fixture_pwd"));
        let reopened = Vault::open(path, b"test-phrase-fixture", false).unwrap();
        assert!(pins(&reopened).unwrap().is_empty());
        remember(&reopened, &id, "234567", 10).unwrap();
        remember(&reopened, &id, "234567", 20).unwrap();
        assert_eq!(remember(&reopened, &id, "345678", 21).unwrap_err(), WRONG);
        assert_eq!(
            pins(&reopened).unwrap().get(&id),
            Some(&("234567".to_owned(), 20))
        );
        let mut login_result = json!({"httpSession":[{"name":"fixture","value":"private-test"}]});
        session::store(&reopened,&id,"123456",&mut login_result).unwrap();
        assert!(login_result["httpSession"].is_null());
        assert!(session::load(&reopened,&id,"654321").is_err());
        assert_eq!(session::load(&reopened,&id,"123456").unwrap()[0]["value"], "private-test");
        session::forget(&reopened,&id).unwrap();
        assert!(session::load(&reopened,&id,"123456").is_err());
        let mut current = read(&reopened, &id).unwrap();
        assert_eq!(current.mall_id, "123456");
        current.verified_at = 43;
        save(&reopened, &id, &current, Some(&next)).unwrap();
        assert_eq!(
            save(&reopened, &id, &current, Some(&next)).unwrap_err(),
            CONFLICT
        );
        current.mall_id = "222222".into();
        assert_eq!(
            save(&reopened, &id, &current, Some(&next)).unwrap_err(),
            WRONG
        );
        let _guard = lock(&dir.path().join(".pdd.lock")).unwrap();
        assert_eq!(lock(&dir.path().join(".pdd.lock")).unwrap_err(), BUSY);
    }
}
