//! One encrypted status row per binding. The lock spans the worker and commit,
//! never a database transaction across a network or interactive login.
use super::*;

// Local upper bound. Only a login or a browser recheck saves a new session.
// checked_at and success_at are observations and must never extend this window.
const SESSION_TTL_SECONDS: u64 = 24 * 60 * 60;
fn deadline(saved_at: u64) -> Option<u64> {
    if saved_at == 0 {
        return None;
    }
    saved_at.checked_add(SESSION_TTL_SECONDS)
}
fn check_at(saved_at: u64, at: u64) -> Result<()> {
    if saved_at > at || deadline(saved_at).is_none_or(|end| at >= end) {
        return Err("session_ttl_expired");
    }
    Ok(())
}
pub(super) fn check_age(saved_at: u64) -> Result<()> {
    check_at(saved_at, now()?)
}
pub(super) fn lock(v: &Vault, key: &str) -> Result<File> {
    if !valid_key(key) {
        return Err(MISSING);
    }
    let path = v.0.join(format!("binding-{key}.lock"));
    if path.try_exists().map_err(|_| IO)? {
        regular(&path, false)?;
    }
    let f = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|_| IO)?;
    f.try_lock().map_err(|_| "binding_busy")?;
    Ok(f)
}
pub(super) fn atomic<T>(v: &Vault, work: impl FnOnce() -> Result<T>) -> Result<T> {
    v.1.query(c"BEGIN IMMEDIATE", &[])?;
    let outcome = work().and_then(|x| {
        v.1.query(c"COMMIT", &[])?;
        Ok(x)
    });
    if outcome.is_err() {
        let _ = v.1.query(c"ROLLBACK", &[]);
    }
    outcome
}
pub(super) fn hint(user: &str) -> String {
    let chars: Vec<_> = user.trim().chars().collect();
    if chars.is_empty() {
        return "未记录账号".into();
    }
    if chars.len() < 5 {
        return "****".into();
    }
    format!(
        "{}***{}{}",
        chars[0],
        chars[chars.len() - 2],
        chars[chars.len() - 1]
    )
}
pub(super) fn new_key() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| IO)?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default, rename_all = "camelCase")]
struct Health {
    state: String,
    checked_at: Option<u64>,
    success_at: Option<u64>,
    login_at: Option<u64>,
    reason: Option<String>,
    business_code: Option<i64>,
    retry_at: Option<u64>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Record {
    pub(super) shop_id: Option<String>,
    main: Health,
    compass: Health,
}
fn exists(v: &Vault) -> Result<bool> {
    Ok(v.1
        .query(
            c"SELECT 1 FROM sqlite_master WHERE type='table' AND name='binding_health'",
            &[],
        )?
        .is_some())
}
pub(super) fn read(v: &Vault, key: &str) -> Result<Record> {
    if !valid_key(key) {
        return Err(MISSING);
    }
    if exists(v)? {
        if let Some(raw) = v.1.query(
            c"SELECT data FROM binding_health WHERE id=?1",
            &[key.as_bytes()],
        )? {
            return serde_json::from_slice(&raw).map_err(|_| IO);
        }
    }
    Ok(Record::default())
}
pub(super) fn remove(v: &Vault, key: &str) -> Result<()> {
    if exists(v)? {
        v.1.query(c"DELETE FROM binding_health WHERE id=?1", &[key.as_bytes()])?;
    }
    Ok(())
}
fn classify(r: &Value) -> &'static str {
    let reason = r["reason"].as_str().unwrap_or("");
    match reason {
        "expired"
        | "login_required"
        | "session_ttl_expired"
        | "no_compass_cookie"
        | "session_not_restored" => "expired",
        "identity_mismatch" | "identity_changed" | "wrong_shop" => "mismatch",
        "verification_required" => "verification_required",
        "risk_controlled" | "platform_risk" | "platform_rejected" => "restricted",
        "permission_denied" => "denied",
        "rate_limited" | "pdd_cooldown" => "rate_limited",
        "network_error" | "timeout" | "request_failed" | "login_network_error" => "network_error",
        "shop_identity_unverified"
        | "identity_unverified"
        | "missing_identity"
        | "page_identity" => "unverified",
        x if x.starts_with("identity_code_")
            || r["failure"]["stage"]
                .as_str()
                .is_some_and(|s| s.starts_with("identity")) =>
        {
            "unverified"
        }
        _ if r["verified"] == true => "ok",
        _ => "query_error",
    }
}
pub(super) fn stop(r: &Value) -> bool {
    matches!(
        classify(r),
        "expired"
            | "mismatch"
            | "unverified"
            | "restricted"
            | "verification_required"
            | "rate_limited"
            | "denied"
    ) || r["reason"] == "http_status"
}
impl Record {
    fn save(&self, v: &Vault, key: &str) -> Result<()> {
        let b = serde_json::to_vec(self).map_err(|_| IO)?;
        v.1.query(c"CREATE TABLE IF NOT EXISTS binding_health(id BLOB PRIMARY KEY,data BLOB NOT NULL) WITHOUT ROWID",&[])?;
        v.1.query(c"INSERT INTO binding_health VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET data=excluded.data",&[key.as_bytes(),&b])?;
        Ok(())
    }
    fn slot(&mut self, compass: bool) -> &mut Health {
        if compass {
            &mut self.compass
        } else {
            &mut self.main
        }
    }
    fn pin(&mut self, id: &str) -> Result<()> {
        if id.is_empty()
            || id == "0"
            || id.len() > 128
            || self.shop_id.as_deref().is_some_and(|x| x != id)
        {
            return Err(WRONG);
        }
        self.shop_id = Some(id.to_owned());
        Ok(())
    }
    pub(super) fn authorized(
        mut self,
        v: &Vault,
        key: &str,
        compass: bool,
        id: &str,
        login: bool,
    ) -> Result<()> {
        self.pin(id)?;
        let at = now()?;
        let h = self.slot(compass);
        *h = Health {
            state: "ok".into(),
            checked_at: Some(at),
            success_at: h.success_at,
            login_at: if login { Some(at) } else { h.login_at },
            ..Default::default()
        };
        self.save(v, key)
    }
    pub(super) fn allow(&self, compass: bool) -> Result<()> {
        let h = if compass { &self.compass } else { &self.main };
        match h.state.as_str() {
            "expired" => Err("login_required"),
            "verification_required" => Err("verification_required"),
            "mismatch" => Err(WRONG),
            "unverified" => Err("shop_identity_unverified"),
            "restricted" => Err("platform_rejected"),
            _ if h.retry_at.unwrap_or_default() > now()? => Err("rate_limited"),
            _ => Ok(()),
        }
    }
    pub(super) fn allow_identity_check(&self) -> Result<()> {
        if self.main.state == "unverified"
            && self.main.reason.as_deref() == Some("identity_unverified")
            && self.main.retry_at.unwrap_or_default() <= now()?
        {
            return Ok(());
        }
        self.allow(false)
    }
    pub(super) fn check_failed(self, v: &Vault, key: &str, result: &Value) -> Result<()> {
        self.scope_failed(v, key, false, result)
    }
    pub(super) fn scope_failed(
        mut self,
        v: &Vault,
        key: &str,
        compass: bool,
        result: &Value,
    ) -> Result<()> {
        // Failed checks do not grant access or downgrade a previous hard stop.
        let state = classify(result);
        let blocked = self.allow(compass).is_err();
        let h = self.slot(compass);
        if !blocked || matches!(state, "expired" | "mismatch" | "verification_required") {
            h.state = if state == "query_error" {
                "unverified".into()
            } else {
                state.into()
            };
            h.reason = result["reason"]
                .as_str()
                .filter(|s| {
                    s.len() < 64
                        && s.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
                })
                .map(str::to_owned);
            h.business_code = result["businessCode"].as_i64();
            h.checked_at = Some(now()?);
            self.save(v, key)?;
        }
        Ok(())
    }
    pub(super) fn observe(mut self, v: &Vault, key: &str, compass: bool, r: &Value) -> Result<()> {
        let mut state = classify(r);
        let mut conflict = state == "mismatch";
        if r["verified"] == true {
            if let Some(id) = r["before"]["id"].as_str() {
                if self.pin(id).is_err() || r["before"] != r["after"] {
                    conflict = true
                }
            } else if !r["before"].is_null() {
                state = "unverified";
            }
        }
        if conflict {
            state = "mismatch";
        }
        let h = self.slot(compass);
        let at = now()?;
        h.checked_at = Some(at);
        h.state = state.into();
        h.reason = if conflict {
            Some(WRONG.into())
        } else {
            r["reason"]
                .as_str()
                .filter(|s| {
                    s.len() <= 64
                        && s.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
                })
                .map(str::to_owned)
        };
        h.business_code = r["businessCode"].as_i64();
        h.retry_at = r["retryAfterSeconds"]
            .as_u64()
            .filter(|&n| n > 0)
            .map(|n| at.saturating_add(n));
        if r["verified"] == true && !conflict && state != "unverified" {
            h.success_at = Some(at);
        }
        self.save(v, key)?;
        if conflict {
            return Err(WRONG);
        }
        if state == "unverified" && r["verified"] == true {
            return Err(UNKNOWN);
        }
        Ok(())
    }
    pub(super) fn show(&self, row: &mut Value, saved: bool) {
        if let Some(id) = &self.shop_id {
            row["shopId"] = json!(id);
        }
        row["httpSaved"] = json!(saved);
        let at = now().unwrap_or_default();
        let view = |h: &Health, has: bool, saved_at: u64| {
            let mut value = json!(h);
            value["ttlSeconds"] = json!(SESSION_TTL_SECONDS);
            value["expiresAt"] = json!(if has { deadline(saved_at) } else { None });
            if h.state.is_empty() || (!has && h.state == "ok") {
                value["state"] = json!(if has { "pending" } else { "missing" });
            }
            if has
                && check_at(saved_at, at).is_err()
                && !matches!(
                    h.state.as_str(),
                    "expired" | "verification_required" | "mismatch" | "restricted" | "unverified"
                )
            {
                value["state"] = json!("expired");
                value["reason"] = json!("session_ttl_expired");
            }
            value
        };
        row["httpHealth"] = view(
            &self.main,
            saved,
            row["verified_at"].as_u64().unwrap_or_default(),
        );
        if row["platform"] == "douyin" {
            row["compassHealth"] = view(
                &self.compass,
                row["compass_saved"] == true,
                row["compass_verified_at"].as_u64().unwrap_or_default(),
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ttl_is_fixed_and_per_login_scope() {
        let at = now().unwrap();
        assert!(check_at(at, at + 86_399).is_ok());
        assert_eq!(check_at(at, at + 86_400), Err("session_ttl_expired"));
        assert!(check_at(0, at).is_err());
        assert!(check_at(at + 1, at).is_err());
        let mut r = Record::default();
        r.main.state = "ok".into();
        r.main.checked_at = Some(at);
        r.main.success_at = Some(at);
        let mut row = json!({"platform":"douyin","verified_at":at-86400,"compass_verified_at":at,"compass_saved":true});
        r.show(&mut row, true);
        assert_eq!(row["httpHealth"]["state"], "expired");
        assert_eq!(row["httpHealth"]["expiresAt"], at);
        assert_eq!(row["compassHealth"]["expiresAt"], at + 86400);
        assert_eq!(row["compassHealth"]["state"], "pending");
        row["verified_at"] = json!(at);
        r.show(&mut row, true);
        assert_eq!(row["httpHealth"]["state"], "ok");
        assert_eq!(row["httpHealth"]["expiresAt"], at + 86400);
        r.main.state = "expired".into();
        r.main.reason = Some("login_required".into());
        r.show(&mut row, true);
        assert_eq!(row["httpHealth"]["reason"], "login_required");
        assert_eq!(r.allow(false), Err("login_required"));
        r.show(&mut row, false);
        assert!(row["httpHealth"]["expiresAt"].is_null());
    }
    #[test]
    fn isolated_state_stop_recover_and_rollback() {
        let dir = tempfile::tempdir().unwrap();
        let v = user_vault::open(dir.path().join("vault"), true).unwrap();
        let k = &new_key().unwrap();
        let guard = lock(&v, k).unwrap();
        assert!(lock(&v, k).is_err());
        drop(guard);
        let get = || read(&v, k).unwrap();
        get().authorized(&v, k, false, "17", true).unwrap();
        assert_eq!(
            atomic(&v, || {
                remove(&v, k)?;
                Err::<(), _>(CONFLICT)
            }),
            Err(CONFLICT)
        );
        assert_eq!(get().shop_id.as_deref(), Some("17"));
        get().observe(&v,k,false,&json!({"reason":"platform_error","businessCode":43001,"failure":{"stage":"identity_before"}})).unwrap();
        assert_eq!(get().allow(false), Err("shop_identity_unverified"));
        assert!(get().allow(true).is_ok());
        get().authorized(&v, k, false, "17", false).unwrap();
        assert!(get().allow(false).is_ok());
        get()
            .observe(
                &v,
                k,
                false,
                &json!({"reason":"rate_limited","retryAfterSeconds":100}),
            )
            .unwrap();
        assert_eq!(get().allow(false), Err("rate_limited"));
        get()
            .observe(&v, k, false, &json!({"reason":"login_required"}))
            .unwrap();
        assert_eq!(get().allow(false), Err("login_required"));
        assert_eq!(get().authorized(&v, k, false, "18", true), Err(WRONG));
        assert_eq!(
            get().observe(
                &v,
                k,
                true,
                &json!({"verified":true,"before":{"id":"18"},"after":{"id":"18"}})
            ),
            Err(WRONG)
        );
        assert_eq!(get().allow(true), Err(WRONG));
        assert!(read(&v, &new_key().unwrap()).unwrap().allow(false).is_ok());
        for (reason, state) in [
            ("login_required", "expired"),
            ("rate_limited", "rate_limited"),
            ("network_error", "network_error"),
            ("permission_denied", "denied"),
            ("verification_required", "verification_required"),
            ("platform_risk", "restricted"),
            ("missing_payload", "query_error"),
        ] {
            assert_eq!(classify(&json!({"reason":reason})), state);
        }
        get()
            .check_failed(&v, k, &json!({"reason":"network_error"}))
            .unwrap();
        assert_eq!(get().allow(false), Err("login_required"));
    }
}
