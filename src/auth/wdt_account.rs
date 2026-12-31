use super::*;
use crate::{args::WdtSubCommand, platforms::wdt};

#[derive(Serialize, Deserialize)]
struct Session {
    tenant: String,
    name: String,
    verified_at: u64,
    cookie: String,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.cookie.zeroize();
    }
}

fn root() -> Result<PathBuf> {
    Ok(crate::runtime::data()?.join("wdt-user-v1"))
}
fn open() -> Result<Vault> {
    user_vault::open(root()?, false).map_err(|e| {
        if e == MISSING {
            "wdt_login_required"
        } else {
            e
        }
    })
}
fn read(v: &Vault, key: &str) -> Result<Session> {
    if !valid_key(key) {
        return Err(MISSING);
    }
    let data = v.1.read(key)?.ok_or(MISSING)?;
    let row: Session = serde_json::from_slice(&data).map_err(|_| IO)?;
    if row.cookie.is_empty() || row.tenant.is_empty() {
        return Err(UNKNOWN);
    }
    Ok(row)
}
fn keys(v: &Vault) -> Result<Vec<String>> {
    let mut ids = Vec::<String>::new();
    while let Some(raw) = v.1.query(
        c"SELECT binding FROM accounts WHERE binding>?1 ORDER BY binding LIMIT 1",
        &[ids.last().map_or(&[][..], |id| id.as_bytes())],
    )? {
        let id = std::str::from_utf8(&raw).map_err(|_| IO)?;
        if !valid_key(id) {
            return Err(IO);
        }
        ids.push(id.to_owned());
    }
    Ok(ids)
}
fn choose(v: &Vault, key: Option<&str>) -> Result<String> {
    if let Some(id) = key {
        return Ok(id.to_owned());
    }
    match keys(v)?.as_slice() {
        [id] => Ok(id.clone()),
        [] => Err("wdt_login_required"),
        _ => Err("wdt_binding_required"),
    }
}
fn summary(v: &Vault, key: &str) -> Result<Value> {
    let s = read(v, key)?;
    let mut row = json!({"platform":"wangdiantong","binding":key,"shop":s.name,"shopId":s.tenant,
        "tenantId":s.tenant,"verified_at":s.verified_at,"session":true,"source":"local","hasPassword":false});
    lifecycle::read(v, key)?.show(&mut row, true);
    Ok(row)
}
pub(super) fn list() -> Result<Value> {
    if !root()?.try_exists().map_err(|_| IO)? {
        return Ok(json!({"shops":[]}));
    }
    let v = open()?;
    let shops = keys(&v)?
        .iter()
        .map(|k| summary(&v, k))
        .collect::<Result<Vec<_>>>()?;
    Ok(json!({"shops":shops}))
}
fn store(v: &Vault, key: Option<&str>, s: &Session, login: bool) -> Result<Value> {
    let id = match key {
        Some(k) => k.to_owned(),
        None => lifecycle::new_key()?,
    };
    lifecycle::atomic(v, || {
        if key.is_some() {
            if read(v, &id)?.tenant != s.tenant {
                return Err(WRONG);
            }
        } else {
            for other in keys(v)? {
                if read(v, &other)?.tenant == s.tenant {
                    return Err("wdt_already_bound");
                }
            }
        }
        v.1.save(&id, &Zeroizing::new(serde_json::to_vec(s).map_err(|_| IO)?))?;
        lifecycle::read(v, &id)?.authorized(v, &id, false, &s.tenant, login)
    })?;
    let mut row = summary(v, &id)?;
    row["saved"] = json!(true);
    row["verified"] = json!(true);
    Ok(row)
}

pub(super) fn login(key: Option<&str>, timeout: u64, expected: Option<&str>) -> Result<Value> {
    // ERP persists the verified session, never the login password.
    let (seller, user, password) = if key.is_none() && std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        console::wangdiantong_password()?
    } else {
        (String::new(), String::new(), String::new())
    };
    let (seller, user, password) = (
        Zeroizing::new(seller),
        Zeroizing::new(user),
        Zeroizing::new(password),
    );
    let v = user_vault::open(root()?, key.is_none())?;
    let _guard = key.map(|k| lifecycle::lock(&v, k)).transpose()?;
    let prior = key.map(|k| read(&v, k)).transpose()?;
    let profile = tempfile::Builder::new()
        .prefix("login-")
        .tempdir_in(&v.0)
        .map_err(|_| IO)?;
    #[derive(Serialize)]
    struct Login<'a> {
        profile: &'a Path,
        timeout: u64,
        seller: &'a str,
        user: &'a str,
        password: &'a str,
        tenant: Option<&'a str>,
        name: Option<&'a str>,
    }
    let bytes = douyin::invoke_bounded(
        Login {
            profile:profile.path(), timeout, seller:&seller, user:&user, password:&password,
            tenant:prior.as_ref().map(|s|s.tenant.as_str()),
            name:prior.as_ref().map(|s|s.name.as_str()),
        },
        worker!("wangdiantong", "wdt-login.mjs"),
        256 * 1024,
    )?;
    let mut reply: Value = serde_json::from_slice(&bytes).map_err(|_| "wdt_login_failed")?;
    if reply["ok"] != true {
        if reply["reason"]=="browser" {return Err("wdt_browser");}
        if reply["reason"]=="window_interrupted" {return Err("login_interrupted");}
        if reply["reason"]=="tenant_ambiguous" {return Err("shop_selector_required");}
        return Err("login_timeout");
    }
    let cookie = match reply["cookie"].take() {
        Value::String(c) if !c.is_empty() => c,
        _ => return Err("wdt_login_failed"),
    };
    let (tenant, name) = wdt::identity(&cookie)?;
    if expected.is_some_and(|s| s != name && s != tenant) {
        return Err(WRONG);
    }
    store(
        &v,
        key,
        &Session {
            tenant,
            name,
            cookie,
            verified_at: now()?,
        },
        true,
    )
}

// This is the only reader of the legacy file. Queries never fall back to it.
fn migrate() -> Result<Value> {
    let path = crate::runtime::data()?.join("wdt-session-v1.json");
    if !path.try_exists().map_err(|_| IO)? {
        return Err("wdt_migration_missing");
    }
    regular(&path, false)?;
    let raw = Zeroizing::new(fs::read(&path).map_err(|_| IO)?);
    let mut old: Value = serde_json::from_slice(&raw).map_err(|_| "wdt_login_required")?;
    let cookie = match old["cookie"].take() {
        Value::String(c) if !c.is_empty() => c,
        _ => return Err("wdt_login_required"),
    };
    let (tenant, name) = wdt::identity(&cookie)?;
    if old["tenantId"]
        .as_str()
        .is_some_and(|id| !id.is_empty() && id != tenant)
        || old["tenantId"]
            .as_u64()
            .is_some_and(|id| id.to_string() != tenant)
    {
        return Err(WRONG);
    }
    let session = Session {
        tenant,
        name,
        cookie,
        verified_at: now()?,
    };
    let v = user_vault::open(root()?, true)?;
    let mut result = store(&v, None, &session, true)?;
    drop(v);
    let v = open()?;
    let key = result["binding"].as_str().ok_or(IO)?;
    let _guard = lifecycle::lock(&v, key)?;
    let saved = read(&v, key)?;
    if saved.cookie != session.cookie || saved.tenant != session.tenant {
        return Err(IO);
    }
    result["legacyRemoved"] = json!(
        fs::read(&path).is_ok_and(|data| Zeroizing::new(data) == raw)
            && fs::remove_file(&path).is_ok()
    );
    Ok(result)
}
fn verify(s: &Session, identity: impl FnOnce(&str) -> Result<(String, String)>) -> Result<String> {
    let (tenant, name) = identity(&s.cookie)?;
    if tenant != s.tenant {
        return Err(WRONG);
    }
    Ok(name)
}
pub(super) fn check(key: &str) -> Result<Value> {
    let v = open()?;
    let _guard = lifecycle::lock(&v, key)?;
    let mut s = read(&v, key)?;
    match verify(&s, wdt::identity) {
        Ok(name) => {
            s.name = name;
            s.verified_at = now()?;
            store(&v, Some(key), &s, false)
        }
        Err(reason) => {
            lifecycle::read(&v, key)?.check_failed(&v, key, &json!({"reason":reason}))?;
            Err(reason)
        }
    }
}
pub(super) fn remove(key: &str) -> Result<Value> {
    let v = open()?;
    remove_from(&v, key)
}
fn remove_from(v: &Vault, key: &str) -> Result<Value> {
    let _guard = lifecycle::lock(v, key)?;
    lifecycle::atomic(v, || {
        read(v, key)?;
        v.1.query(c"DELETE FROM accounts WHERE binding=?1", &[key.as_bytes()])?;
        lifecycle::remove(v, key)
    })?;
    Ok(json!({"platform":"wangdiantong","removed":true}))
}
fn verified_query(
    s: &Session,
    mut identity: impl FnMut(&str) -> Result<(String, String)>,
    query: impl FnOnce(&str) -> Result<Value>,
) -> Result<Value> {
    verify(s, &mut identity)?;
    let result = query(&s.cookie)?;
    verify(s, identity)?;
    Ok(result)
}
pub(super) fn execute(cmd: &WdtSubCommand, key: Option<&str>) -> Result<Value> {
    match cmd {
        WdtSubCommand::Login { login_timeout } => return login(key, *login_timeout, None),
        WdtSubCommand::MigrateSession => {
            return if key.is_none() {
                migrate()
            } else {
                Err("invalid_arguments")
            }
        }
        _ => (),
    }
    let v = open()?;
    let id = choose(&v, key)?;
    let _guard = lifecycle::lock(&v, &id)?;
    let s = read(&v, &id)?;
    let health = lifecycle::read(&v, &id)?;
    if health.shop_id.as_deref() != Some(s.tenant.as_str()) {
        return Err(WRONG);
    }
    health.allow(false)?;
    lifecycle::check_age(s.verified_at)?;
    let result = verified_query(&s, wdt::identity, |cookie| wdt::query(cmd, cookie));
    let event = match &result {
        Ok(_) => json!({"verified":true}),
        Err(reason) => json!({"verified":false,"reason":reason}),
    };
    health.observe(&v, &id, false, &event)?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(id: &str) -> Session {
        Session {
            tenant: id.into(),
            name: "测试企业".into(),
            verified_at: now().unwrap(),
            cookie: "fixture-only".into(),
        }
    }
    #[test]
    fn wdt_encrypted_bindings_are_isolated() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("vault");
        let v = user_vault::open(path.clone(), true).unwrap();
        let first = store(&v, None, &fixture("one"), true).unwrap();
        let id = first["binding"].as_str().unwrap();
        assert!(!first.to_string().contains("fixture-only"));
        assert_eq!(choose(&v, None).unwrap(), id);
        assert_eq!(
            store(&v, None, &fixture("one"), true),
            Err("wdt_already_bound")
        );
        assert_eq!(store(&v, Some(id), &fixture("two"), true), Err(WRONG));
        let second = store(&v, None, &fixture("two"), true).unwrap();
        drop(v);
        let v = user_vault::open(path, false).unwrap();
        assert_eq!(choose(&v, None), Err("wdt_binding_required"));
        assert_eq!(read(&v, id).unwrap().tenant, "one");
        assert_eq!(
            store(&v, Some(id), &fixture("one"), false).unwrap()["binding"],
            id
        );
        remove_from(&v, id).unwrap();
        assert!(read(&v, id).is_err());
        assert!(lifecycle::read(&v, id).unwrap().shop_id.is_none());
        assert_eq!(choose(&v, None).unwrap(), second["binding"]);
    }
    #[test]
    fn wdt_query_stops_on_refusal_or_either_identity_mismatch() {
        let s = fixture("one");
        let ok = |_: &str| Ok(("one".to_string(), "测试企业".to_string()));
        assert_eq!(verified_query(&s, ok, |_| Ok(json!(42))), Ok(json!(42)));
        assert_eq!(
            verified_query(&s, ok, |_| Err("permission_denied")),
            Err("permission_denied")
        );
        assert_eq!(
            verified_query(&s, |_| Err("login_required"), |_| panic!()),
            Err("login_required")
        );
        assert_eq!(
            verified_query(&s, |_| Ok(("two".into(), "".into())), |_| panic!()),
            Err(WRONG)
        );
        let mut ids = ["one", "two"].into_iter();
        assert_eq!(
            verified_query(
                &s,
                |_| Ok((ids.next().unwrap().into(), String::new())),
                |_| Ok(json!(42))
            ),
            Err(WRONG)
        );
    }
}
