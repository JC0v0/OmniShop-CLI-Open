//! Kuaishou seller login and read-only HTTP queries. The browser is used only
//! for the official password form, optional captcha, shop selection and
//! identity recheck. All business data uses the vaulted HTTP cookie session.
use super::*;
use crate::args::KuaishouCommand;
use chrono::NaiveDate;
use std::{collections::HashSet, io::Read};
use zeroize::Zeroize;

const ENTRY: (&str, &str) = worker!("kuaishou", "kuaishou-entry.mjs");
const CATALOG: &str = include_str!("../../packages/kuaishou/kuaishou-catalog.json");
const INPUT: &str = "kuaishou_invalid_input";
const NO_LOGIN: &str = "kuaishou_http_session_required";
const UNAVAILABLE: &str = "kuaishou_http_session_required";

fn vault_root() -> Result<PathBuf> {
    Ok(crate::runtime::data()?.join("kuaishou-user-v1"))
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(deny_unknown_fields)]
struct Form {
    #[serde(default)]
    shop: String,
    user: String,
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
    stream.take(8193).read_to_end(&mut bytes).map_err(|_| INPUT)?;
    if bytes.len() > 8192 { return Err(INPUT); }
    let mut f: Form = serde_json::from_slice(&bytes).map_err(|_| INPUT)?;
    f.user = f.user.trim().into();
    f.shop = f.shop.trim().into();
    if f.shop.chars().count() > 128 || f.shop.chars().any(char::is_control)
        || f.user.is_empty() || f.user.len() > 254
        || f.user.chars().any(|c| c.is_control() || c.is_whitespace())
        || f.password.is_empty() || f.password.len() > 512
        || f.password.chars().any(char::is_control)
    { return Err(INPUT); }
    Ok(f)
}
fn form_from_pipe() -> Result<Form> {
    let stdin = std::io::stdin();
    if !storage::stdin_is_pipe() { return Err(INPUT); }
    decode_form(stdin.lock())
}

#[derive(Serialize, Deserialize, Clone)]
struct Record {
    shop: String,
    shop_id: String,
    profile: String,
    #[serde(default,skip_serializing_if="Option::is_none")]
    stamp: Option<ProfileStamp>,
    #[serde(default,skip_serializing_if="Option::is_none")]
    operator: Option<String>,
    verified_at: u64,
    form: Form,
}
impl Record {
    fn path(&self, v: &Vault) -> Result<PathBuf> {
        if !safe_profile(&self.profile) { return Err(PROFILE_INVALID); }
        let p = v.0.join(&self.profile);
        let stamp=ProfileStamp::inspect(&p)?;
        if self.stamp.as_ref().is_some_and(|s|s!=&stamp){return Err(PROFILE_INVALID)}
        Ok(p)
    }
    fn summary(&self, key: &str) -> Value {
        json!({"platform":"kuaishou","binding":key,"shop":self.shop,"shopId":self.shop_id,
            "session":true,"browser":"saved","source":"local","verified_at":self.verified_at,
            "accountHint":lifecycle::hint(&self.form.user),"httpSaved":true,"hasPassword":!self.form.password.is_empty()})
    }
}

fn valid_name(s: &str) -> bool {
    !s.is_empty() && s.trim() == s && s.chars().count() <= 128 && !s.chars().any(char::is_control)
}
fn valid_id(s: &str) -> bool {
    (1..=32).contains(&s.len()) && !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit())
}
fn safe_profile(s: &str) -> bool {
    s.starts_with("profile-") && s.len() <= 96
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn table(v: &Vault) -> Result<bool> {
    Ok(v.1.query(c"SELECT 1 FROM sqlite_master WHERE type='table' AND name='kuaishou_accounts'", &[])?.is_some())
}
fn read(v: &Vault, key: &str) -> Result<Record> {
    if !valid_key(key) || !table(v)? { return Err(MISSING); }
    let bytes = v.1.query(c"SELECT data FROM kuaishou_accounts WHERE id=?1", &[key.as_bytes()])?.ok_or(MISSING)?;
    serde_json::from_slice(&bytes).map_err(|_| IO)
}
fn save(v: &Vault, key: &str, next: &Record, old: Option<&Record>) -> Result<()> {
    if !valid_key(key) || !valid_name(&next.shop) || !valid_id(&next.shop_id) { return Err(UNKNOWN); }
    let bytes = Zeroizing::new(serde_json::to_vec(next).map_err(|_| IO)?);
    v.1.query(c"CREATE TABLE IF NOT EXISTS kuaishou_accounts(id BLOB PRIMARY KEY,shop_id BLOB NOT NULL,data BLOB NOT NULL) WITHOUT ROWID", &[])?;
    if let Some(previous) = old {
        if previous.shop != next.shop || previous.shop_id != next.shop_id { return Err(WRONG); }
        if previous.operator.is_some() && previous.operator!=next.operator{return Err(WRONG)}
        let old_data=Zeroizing::new(serde_json::to_vec(previous).map_err(|_|IO)?);
        v.1.query(c"UPDATE kuaishou_accounts SET data=?1 WHERE id=?2 AND data=?3", &[&bytes, key.as_bytes(),&old_data])?;
    } else {
        let mut last=String::new();
        while let Some(row)=v.1.query(c"SELECT id FROM kuaishou_accounts WHERE id>?1 AND shop_id=?2 ORDER BY id LIMIT 1",&[last.as_bytes(),next.shop_id.as_bytes()])?{
            last=std::str::from_utf8(&row).map_err(|_|IO)?.to_owned();
            let prior=read(v,&last)?;
            if prior.form.user.eq_ignore_ascii_case(&next.form.user) || prior.profile==next.profile{return Err("kuaishou_shop_exists")}
        }
        v.1.query(c"INSERT OR IGNORE INTO kuaishou_accounts(id,shop_id,data) VALUES(?1,?2,?3)",
            &[key.as_bytes(), next.shop_id.as_bytes(), &bytes])?;
    }
    if v.1.query(c"SELECT changes()", &[])?.as_deref().map(Vec::as_slice) != Some(b"1") {
        return Err("kuaishou_shop_exists");
    }
    Ok(())
}
fn remove_record(v: &Vault, key: &str) -> Result<()> {
    v.1.query(c"DELETE FROM kuaishou_accounts WHERE id=?1", &[key.as_bytes()])?;
    Ok(())
}

struct Shop { name: String, key: String, shop_id: String, summary: Value }
fn shops() -> Result<Vec<Shop>> {
    let root = vault_root()?;
    if !root.try_exists().map_err(|_| IO)? { return Ok(vec![]); }
    let v = user_vault::open(root, false)?;
    if !table(&v)? { return Ok(vec![]); }
    let mut out = vec![];
    let mut last = String::new();
    while let Some(key) = v.1.query(c"SELECT id FROM kuaishou_accounts WHERE id>?1 ORDER BY id LIMIT 1", &[last.as_bytes()])? {
        let id = std::str::from_utf8(&key).map_err(|_| IO)?;
        let rec = read(&v, id)?;
        let mut summary = rec.summary(id);
        lifecycle::read(&v,id)?.show(&mut summary,kuaishou_session::load(&v, id, &rec.shop_id).is_ok());
        out.push(Shop { name: rec.shop, key: id.into(), shop_id: rec.shop_id, summary });
        last = id.into();
    }
    out.sort_by(|a,b| a.name.cmp(&b.name));
    Ok(out)
}
fn select<'a>(rows: &'a [Shop], names: &[String], key: Option<&str>, all: bool) -> Result<Vec<&'a Shop>> {
    if u8::from(!names.is_empty()) + u8::from(key.is_some()) + u8::from(all) != 1 {
        return Err("shop_selector_required");
    }
    for name in names {
        if !rows.iter().any(|r| &r.name == name) { return Err("shop_not_found"); }
    }
    let mut selected = vec![]; let mut seen = HashSet::new();
    for s in rows {
        if all || names.contains(&s.name) || Some(s.key.as_str()) == key {
            if !seen.insert(&s.name) { return Err("shop_ambiguous"); }
            selected.push(s);
        }
    }
    if selected.is_empty() { return Err(if all { NO_LOGIN } else { "shop_not_found" }); }
    Ok(selected)
}

fn lock(path: &Path) -> Result<File> {
    let f = File::options().read(true).write(true).create(true).truncate(false).open(path).map_err(|_| "kuaishou_profile_busy")?;
    f.try_lock().map_err(|_| "kuaishou_profile_busy")?;
    Ok(f)
}
fn invoke(req: impl Serialize) -> Result<Value> {
    let raw = douyin::invoke_bounded(req, ENTRY, 8 * 1024 * 1024)?;
    serde_json::from_slice(&raw).map_err(|_| "invalid_response")
}
fn result_error(v: &Value) -> &'static str {
    match v["reason"].as_str().unwrap_or_default() {
        "wrong_shop" | "identity_changed" => "wrong_shop",
        "login_required" => "login_required",
        "permission_denied" => "permission_denied",
        "rate_limited" => "rate_limited",
        "verification_required" => "verification_required",
        "profile_busy" => "kuaishou_profile_busy",
        "window_interrupted" => "login_interrupted",
        "browser" => "ks_browser",
        "form" => "ks_form_changed",
        "invalid_credentials" => "kuaishou_invalid_credentials",
        "login_timeout" | "timeout" => "login_timeout",
        "shop_selector_required" => "shop_selector_required",
        "shop_identity_unverified" => "shop_identity_unverified",
        "network_error" => "network_error",
        _ => "kuaishou_failed",
    }
}
fn validate(v: &Value, name: Option<&str>, id: Option<&str>) -> Result<(String,String)> {
    if v["verified"] != true { return Err(result_error(v)); }
    let before = &v["before"]; let after = &v["after"];
    let shop = before["name"].as_str().filter(|s| valid_name(s)).ok_or(UNKNOWN)?;
    let shop_id = before["id"].as_str().filter(|s| valid_id(s)).ok_or(UNKNOWN)?;
    if after["name"].as_str() != Some(shop) || after["id"].as_str() != Some(shop_id) { return Err(WRONG); }
    if name.is_some_and(|n| n != shop) || id.is_some_and(|i| i != shop_id) { return Err(WRONG); }
    Ok((shop.into(), shop_id.into()))
}

pub(super) fn login(name: Option<&str>, client: bool, timeout: u64, key: Option<&str>) -> Result<Value> {
    let input = if client { form_from_pipe()? }
    else if key.is_none() && std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        let (user,password) = console::account_password(Platform::Kuaishou)?;
        Form { shop: name.unwrap_or_default().into(), user, password }
    } else {
        Form { shop: name.unwrap_or_default().into(), user: String::new(), password: String::new() }
    };
    let v = user_vault::open(vault_root()?, key.is_none())?;
    let _binding=key.map(|k|lifecycle::lock(&v,k)).transpose()?;
    let old = key.map(|id| read(&v, id)).transpose()?;
    let expect_name = old.as_ref().map(|r| r.shop.clone()).or_else(|| (!input.shop.is_empty()).then(|| input.shop.clone()));
    let expect_id = old.as_ref().map(|r| r.shop_id.clone());
    let credentials = old.as_ref().map(|r| r.form.clone()).unwrap_or(input);
    let prior = old.as_ref().map(|r| r.path(&v)).transpose()?;
    let staged=douyin::stage(&v)?;
    let profile=staged.path().to_owned();
    let _guard = lock(&profile.join(".ks.lock"))?;
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Job<'a> { action: &'static str, profile: &'a Path, shop: Option<&'a str>, shop_id: Option<&'a str>, credentials: &'a Form, timeout: u64 }
    let mut result = invoke(Job { action: "login", profile: &profile, shop: old.as_ref().map(|r|r.shop.as_str()), shop_id: expect_id.as_deref(), credentials: &credentials, timeout })?;
    let (shop, shop_id) = validate(&result, expect_name.as_deref(), expect_id.as_deref())?;
    let profile_name = profile.file_name().and_then(|x| x.to_str()).filter(|x| safe_profile(x)).ok_or(PROFILE_INVALID)?.to_owned();
    let binding=match key{Some(k)=>k.to_owned(),None=>lifecycle::new_key()?};
    if key.is_none() && read(&v, &binding).is_ok() { return Err("kuaishou_shop_exists"); }
    let operator=Some(result["operator"].as_str().filter(|s|valid_id(s)).ok_or(UNKNOWN)?.to_owned());
    let next = Record { shop, shop_id, profile: profile_name, stamp:Some(ProfileStamp::inspect(&profile)?), operator, verified_at: now()?, form: credentials };
    lifecycle::atomic(&v,||{
        save(&v, &binding, &next, old.as_ref())?;
        kuaishou_session::allow_independent_accounts(&v)?;
        kuaishou_session::store(&v,&binding,&next.shop_id,&mut result)?;
        lifecycle::read(&v,&binding)?.authorized(&v,&binding,false,&next.shop_id,true)
    })?;
    let _=staged.keep();
    if let Some(dir)=prior{if old.as_ref().is_some_and(|r|r.path(&v).as_ref().ok()==Some(&dir)){let _=fs::remove_dir_all(dir);}}
    let mut row=next.summary(&binding);
    lifecycle::read(&v,&binding)?.show(&mut row,true);
    Ok(row)
}

fn check(s: &Shop, relogin: bool, timeout: u64) -> Result<Value> {
    let v = user_vault::open(vault_root()?, false)?;
    let _binding=lifecycle::lock(&v,&s.key)?;
    let old = read(&v, &s.key)?;
    let prior = old.path(&v)?;
    // Re-login on a brand-new browser profile: the saved session's device id
    // may be risk-flagged, so reuse of the old profile would keep it.
    let staged = if relogin { Some(douyin::stage(&v)?) } else { None };
    let profile = match &staged { Some(x) => x.path().to_owned(), None => prior.clone() };
    let _guard = lock(&profile.join(".ks.lock"))?;
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Job<'a> { action: &'static str, profile: &'a Path, shop: &'a str, shop_id: &'a str, credentials: Option<&'a Form>, timeout: u64 }
    let mut result = invoke(Job { action: if relogin { "login" } else { "check" }, profile: &profile, shop: &old.shop, shop_id: &old.shop_id, credentials: relogin.then_some(&old.form), timeout })?;
    if result["verified"]!=true{lifecycle::read(&v,&s.key)?.check_failed(&v,&s.key,&result)?;}
    let (shop, shop_id) = validate(&result, Some(&old.shop), Some(&old.shop_id))?;
    let mut next = old.clone(); next.shop = shop; next.shop_id = shop_id; next.verified_at = now()?;
    if relogin {
        next.profile = profile.file_name().and_then(|x| x.to_str()).filter(|x| safe_profile(x)).ok_or(PROFILE_INVALID)?.to_owned();
    }
    next.stamp=Some(ProfileStamp::inspect(&profile)?);
    next.operator=Some(result["operator"].as_str().filter(|s|valid_id(s)).ok_or(UNKNOWN)?.to_owned());
    lifecycle::atomic(&v,||{
        save(&v,&s.key,&next,Some(&old))?;
        kuaishou_session::store(&v,&s.key,&next.shop_id,&mut result)?;
        lifecycle::read(&v,&s.key)?.authorized(&v,&s.key,false,&next.shop_id,false)
    })?;
    if let Some(st) = staged { let _ = st.keep(); }
    if relogin && prior != profile { let _ = fs::remove_dir_all(&prior); }
    let mut row = next.summary(&s.key);
    lifecycle::read(&v,&s.key)?.show(&mut row,true);
    row["verified"] = json!(true);
    row["browser"] = json!(if relogin { "relogin" } else { "session_checked" });
    Ok(row)
}
fn remove(key: &str) -> Result<Value> {
    let v = user_vault::open(vault_root()?, false)?;
    let _binding=lifecycle::lock(&v,key)?;
    let old = read(&v, key)?;
    let path = old.path(&v)?;
    let _guard = lock(&path.join(".ks.lock"))?;
    drop(_guard);
    fs::remove_dir_all(&path).map_err(|_| "kuaishou_profile_busy")?;
    lifecycle::atomic(&v,||{
        if let Ok(saved) = kuaishou_session::load(&v, key, &old.shop_id) {
            kuaishou_session::forget(&v, key, &old.shop_id, &saved)?;
        }
        remove_record(&v,key)?;
        lifecycle::remove(&v,key)
    })?;
    Ok(json!({"removed":true,"platform":"kuaishou"}))
}

fn run_http(s: &Shop, mut job: Value) -> Result<Value> {
    let v = user_vault::open(vault_root()?, false)?;
    let _binding=lifecycle::lock(&v,&s.key)?;
    let health=lifecycle::read(&v,&s.key)?;
    health.allow(false)?;
    let rec=read(&v,&s.key)?;
    if rec.shop!=s.name || rec.shop_id!=s.shop_id || health.shop_id.as_deref().is_some_and(|x|x!=s.shop_id){return Err(WRONG)}
    lifecycle::check_age(rec.verified_at)?;
    let saved = kuaishou_session::load(&v, &s.key, &s.shop_id)?;
    job["operator"]=json!(rec.operator);
    job["httpSession"] = saved.state.clone();
    job["shop"] = json!(s.name);
    job["shopId"] = json!(s.shop_id);
    job["transport"] = json!("http");
    let result = invoke(&job)?;
    job["httpSession"].take();
    if result["verified"] == true {
        let _ = validate(&result, Some(&s.name), Some(&s.shop_id))?;
    }
    health.observe(&v,&s.key,false,&result)?;
    if result["reason"] == "login_required" {
        kuaishou_session::forget(&v, &s.key, &s.shop_id, &saved)?;
    }
    Ok(result)
}
fn query_message(reason: &str) -> &'static str {
    match reason {
        "verification_required" => "快手需要重新验证，请运行 omnishop.exe kuaishou relogin --binding 绑定编号，完成验证后再查询。",
        "login_required" => "快手登录已失效，请运行 omnishop.exe kuaishou relogin --binding 绑定编号。",
        "rate_limited" => "快手提示操作频繁，已停止本轮查询。",
        "wrong_shop" | "shop_identity_unverified" => "快手店铺身份未通过核对，已舍弃本次结果。",
        _ => "快手查询未通过核对，请查看 reason 字段。",
    }
}
fn write_result(tmp: Option<tempfile::NamedTempFile>, path: Option<&Path>, report: Value) -> Result<Value> {
    if let (Some(mut tmp), Some(path)) = (tmp, path) {
        if report["verified"] == true {
            serde_json::to_writer_pretty(tmp.as_file_mut(), &report).map_err(|_| "output_failed")?;
            tmp.as_file().sync_all().map_err(|_| "output_failed")?;
            tmp.persist_noclobber(path).map_err(|_| "output_failed")?;
        }
    }
    Ok(report)
}
fn targets(words: &[String]) -> Result<Vec<String>> {
    let items: Vec<Value> = serde_json::from_str(CATALOG).map_err(|_| "invalid_catalog")?;
    let all: Vec<String> = items.iter().filter_map(|r| r["key"].as_str().map(str::to_owned)).collect();
    let mut out = vec![];
    for word in words {
        let word = word.trim().strip_prefix("kuaishou.").unwrap_or(word.trim());
        let aliases: Vec<&str> = match word {
            "all" | "daily" | "全部" | "日报" => all.iter().map(String::as_str).collect(),
            "compass" | "罗盘" | "数据罗盘" => vec!["trade","refunds","trend","refundTrend","products","goods"],
            "product" | "item" => vec!["products"],
            other => vec![other],
        };
        for alias in aliases {
            let id = items.iter().find(|r| r["key"] == alias || r["name"] == alias)
                .and_then(|r| r["key"].as_str()).ok_or("kuaishou_invalid_target")?.to_owned();
            if !out.contains(&id) { out.push(id); }
        }
    }
    if out.is_empty() { return Err("kuaishou_invalid_target"); }
    Ok(out)
}
fn day(date: Option<NaiveDate>) -> Result<NaiveDate> {
    let yesterday = crate::model::yesterday();
    let d = date.unwrap_or(yesterday);
    if d > yesterday.succ_opt().ok_or("kuaishou_date")? { return Err("kuaishou_date"); }
    Ok(d)
}

pub(super) fn execute(cmd: &KuaishouCommand, key: Option<&str>) -> Result<Value> {
    use KuaishouCommand::*;
    match cmd {
        List { .. } | Shops | Login { .. } if key.is_some() => return Err("invalid_arguments"),
        List { section } => {
            let mut items: Vec<Value> = serde_json::from_str(CATALOG).map_err(|_| "invalid_catalog")?;
            if let Some(word) = section {
                let keys = targets(std::slice::from_ref(word))?;
                items.retain(|e| e["key"].as_str().is_some_and(|s| keys.iter().any(|k| k == s)));
            }
            return Ok(json!({"platform":"kuaishou","transport":"http","endpoint_count":items.len(),"endpoints":items,
                "groups":{"daily":["trade","refunds","trend","refundTrend","products","aftersales","returns","goods","packages","orders"],"compass":["trade","refunds","trend","refundTrend","products","goods"]}}));
        }
        Login { shop, client_input } => return login(shop.as_deref(), *client_input, 600, None),
        Remove { confirm: false } => return Err("confirmation_required"),
        _ => (),
    }
    let rows = shops()?;
    match cmd {
        List { .. } | Login { .. } => unreachable!(),
        Shops => Ok(json!({"shops":rows.iter().map(|r| &r.summary).collect::<Vec<_>>()})),
        Relogin | Remove { .. } => {
            let k = key.ok_or(MISSING)?;
            let s = select(&rows, &[], Some(k), false)?[0];
            if matches!(cmd, Relogin) { login(None,false,600,Some(&s.key)) } else { remove(k) }
        }
        Check { shop } => {
            let names: Vec<String> = shop.iter().cloned().collect();
            let s = select(&rows, &names, key, false)?[0];
            check(s, false, 600)
        }
        Get { targets: words, shop, all_shops, date, limit, output } => {
            let date = day(*date)?;
            let names = targets(words)?;
            let selected = select(&rows, shop, key, *all_shops)?;
            let path = output.as_deref();
            let tmp = path.map(compass::prepare_output).transpose()?;
            let mut results = vec![]; let mut ids = HashSet::new(); let mut stopped = false;
            for s in selected {
                if stopped { results.push(json!({"target":s.name,"verified":false,"complete":false,"reason":"not_attempted"})); continue; }
                let req = json!({"action":"get","date":date,"selection":names,"limit":limit});
                let mut r = run_http(s, req).unwrap_or_else(|reason| json!({"verified":false,"complete":false,"target":s.name,"reason":reason}));
                if let Some(reason) = r["reason"].as_str() {
                    r["message"] = json!(query_message(reason));
                }
                if r["verified"] == true {
                    let id = r["before"]["id"].as_str().ok_or(UNKNOWN)?;
                    if !ids.insert(id.to_owned()) { return Err(WRONG); }
                    let data = r["endpoints"].as_array().ok_or(UNKNOWN)?;
                    if data.len() != names.len() || data.iter().zip(&names).any(|(a,b)| a["key"] != b.as_str()) { return Err(UNKNOWN); }
                }
                stopped = lifecycle::stop(&r) || matches!(r["reason"].as_str(), Some("rate_limited"|"login_required"|"permission_denied"|"verification_required"|"wrong_shop"|"platform_rejected"|"parameter_error"|"shop_identity_unverified"|"kuaishou_http_session_required"));
                results.push(r);
            }
            let n = results.iter().filter(|r| r["verified"] == true).count();
            let complete = results.iter().all(|r| r["complete"] == true);
            let report = json!({"platform":"kuaishou","transport":"http","timezone":"Asia/Shanghai","date":date,"targets":names,
                "verified":n>0,"complete":complete,"shop_count":results.len(),"verified_shops":n,"shops":results});
            write_result(tmp, path, report)
        }
        Cs { view, shop, date, page, page_size, staff_id, output } => {
            let date = day(*date)?;
            if !["staff","core","core-trend","efficiency","realtime","examine","sale","consult","task"].contains(&view.as_str()) {
                return Err("kuaishou_invalid_view");
            }
            let s = select(&rows, shop.as_slice(), key, false)?[0];
            let path = output.as_deref();
            let tmp = path.map(compass::prepare_output).transpose()?;
            let req = json!({"action":"cs","view":view,"date":date,"page":page,"pageSize":page_size,"staffId":staff_id});
            let mut r = run_http(s, req).unwrap_or_else(|reason| json!({"verified":false,"complete":false,"target":s.name,"reason":reason}));
            if let Some(reason) = r["reason"].as_str() { r["message"] = json!(query_message(reason)); }
            write_result(tmp, path, r)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args::{Cli, Command};
    use clap::Parser;

    #[test]
    fn only_kuaishou_reads_are_available() {
        let parse = |words: &[&str]| Cli::try_parse_from(
            ["omnishop", "kuaishou"].into_iter().chain(words.iter().copied())
        );
        assert!(matches!(parse(&["get", "daily", "--shop", "测试店"]).unwrap().command, Command::Kuaishou(_)));
        for invalid in [
            &["get", "all", "--shop", "甲", "--all-shops"][..],
            &["get", "trade", "--mode", "browser"],
            &["send", "--shop", "甲"],
            &["get", "trade", "--shop", ""],
        ] {
            assert!(parse(invalid).is_err(), "{invalid:?}");
        }
        let all = targets(&["全部".into()]).unwrap();
        assert_eq!(all.len(), 10);
        assert_eq!(targets(&["daily".into()]).unwrap(), all);
        assert!(targets(&["unknown".into()]).is_err());
        assert_eq!(targets(&["kuaishou.products".into()]).unwrap(), ["products"]);
    }
}
