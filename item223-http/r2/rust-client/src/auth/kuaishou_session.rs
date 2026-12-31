//! Encrypted HTTP session storage. Call `store` only after an independently
//! verified login or session check, using the verified stable shop ID.
use super::*;

const MISSING_HTTP: &str = "kuaishou_http_session_required";
const MAX_SESSION: usize = 120_000;

fn valid_shop_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-.:".contains(&b))
        && !matches!(id, "0" | "unknown" | "null" | "undefined")
}

fn exists(v: &Vault) -> Result<bool> {
    Ok(v.1.query(c"SELECT 1 FROM sqlite_master WHERE type='table' AND name='kuaishou_http_sessions'", &[])?.is_some())
}

// Only called after verifying a distinct account binding, in the same transaction.
pub(super) fn allow_independent_accounts(v:&Vault)->Result<()> {
    if v.1.query(c"SELECT 1 FROM pragma_index_list('kuaishou_http_sessions') WHERE origin='u'",&[])?.is_some(){
        v.1.query(c"ALTER TABLE kuaishou_http_sessions RENAME TO ks_http_legacy",&[])?;
        v.1.query(c"CREATE TABLE kuaishou_http_sessions(id BLOB PRIMARY KEY,shop BLOB NOT NULL,data BLOB NOT NULL) WITHOUT ROWID",&[])?;
        v.1.query(c"INSERT INTO kuaishou_http_sessions SELECT id,shop,data FROM ks_http_legacy",&[])?;
        v.1.query(c"DROP TABLE ks_http_legacy",&[])?;
    }
    Ok(())
}
pub(super) struct SavedSession {
    pub(super) state: Value,
    snapshot: Zeroizing<Vec<u8>>,
}

/// Expiry applies only to the session used by the failed request.
pub(super) fn forget(v: &Vault, key: &str, shop_id: &str, used: &SavedSession) -> Result<()> {
    if !valid_key(key) || !valid_shop_id(shop_id) { return Err(WRONG); }
    if exists(v)? {
        v.1.query(c"DELETE FROM kuaishou_http_sessions WHERE id=?1 AND shop=?2 AND data=?3",
            &[key.as_bytes(), shop_id.as_bytes(), &used.snapshot])?;
    }
    Ok(())
}

/// Consume the secret field even on failure so callers cannot expose it in output.
pub(super) fn store(v: &Vault, key: &str, shop_id: &str, result: &mut Value) -> Result<()> {
    let state = result.as_object_mut().ok_or(MISSING_HTTP)?
        .remove("httpSession").unwrap_or(Value::Null);
    if !valid_key(key) || !valid_shop_id(shop_id) { return Err(WRONG); }
    if !state.as_array().is_some_and(|a| !a.is_empty()) { return Err(MISSING_HTTP); }
    let mut bytes = Zeroizing::new(vec![0; 16]);
    getrandom::fill(&mut bytes).map_err(|_| IO)?;
    serde_json::to_writer(&mut *bytes, &state).map_err(|_| IO)?;
    if bytes.len() - 16 > MAX_SESSION { return Err("session_too_large"); }
    v.1.query(c"CREATE TABLE IF NOT EXISTS kuaishou_http_sessions(id BLOB PRIMARY KEY,shop BLOB UNIQUE NOT NULL,data BLOB NOT NULL) WITHOUT ROWID", &[])?;
    v.1.query(c"INSERT OR IGNORE INTO kuaishou_http_sessions(id,shop,data) VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET data=excluded.data WHERE shop=excluded.shop", &[key.as_bytes(), shop_id.as_bytes(), &bytes])?;
    if v.1.query(c"SELECT changes()", &[])?.as_deref().map(Vec::as_slice) != Some(b"1") { return Err(WRONG); }
    Ok(())
}

pub(super) fn load(v: &Vault, key: &str, shop_id: &str) -> Result<SavedSession> {
    if !valid_key(key) || !valid_shop_id(shop_id) || !exists(v)? { return Err(MISSING_HTTP); }
    let bytes = v.1.query(c"SELECT data FROM kuaishou_http_sessions WHERE id=?1 AND shop=?2", &[key.as_bytes(), shop_id.as_bytes()])?.ok_or(MISSING_HTTP)?;
    let payload = bytes.get(16..).filter(|payload| payload.len() <= MAX_SESSION).ok_or(MISSING_HTTP)?;
    let value: Value = serde_json::from_slice(payload).map_err(|_| MISSING_HTTP)?;
    if !value.as_array().is_some_and(|a| !a.is_empty()) { return Err(MISSING_HTTP); }
    Ok(SavedSession { state: value, snapshot: bytes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolated_vault_binding_limits_and_expiry() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("kuaishou-user-v1");
        let v = user_vault::open(root.clone(), true).unwrap();
        let key = "a".repeat(64);
        let other = "b".repeat(64);
        let mut result = json!({"httpSession":[{"name":"secret","value":"private-cookie"}]});
        store(&v, &key, "shop-123", &mut result).unwrap();
        assert!(result["httpSession"].is_null());
        let old = load(&v, &key, "shop-123").unwrap();
        assert_eq!(old.state[0]["value"], "private-cookie");
        assert!(load(&v, &key, "shop-456").is_err());
        let mut mismatch = json!({"httpSession":[{"value":"new"}]});
        assert_eq!(store(&v, &key, "shop-456", &mut mismatch), Err(WRONG));
        assert!(mismatch["httpSession"].is_null());
        let mut duplicate = json!({"httpSession":[{"value":"new"}]});
        assert_eq!(store(&v, &other, "shop-123", &mut duplicate), Err(WRONG));
        let mut large = json!({"httpSession":["x".repeat(MAX_SESSION)]});
        assert_eq!(store(&v, &key, "shop-123", &mut large), Err("session_too_large"));
        assert!(large["httpSession"].is_null());
        let mut missing = json!({});
        assert_eq!(store(&v, &key, "shop-123", &mut missing), Err(MISSING_HTTP));
        for mut malformed in [Value::Null, json!([]), json!("not-an-object")] {
            assert_eq!(store(&v, &key, "shop-123", &mut malformed), Err(MISSING_HTTP));
        }
        assert_eq!(load(&v, &key, "shop-123").unwrap().state, old.state);
        drop(v);
        let v = user_vault::open(root, false).unwrap();
        store(&v, &key, "shop-123", &mut json!({"httpSession":old.state})).unwrap();
        forget(&v, &key, "shop-123", &old).unwrap();
        let current = load(&v, &key, "shop-123").unwrap();
        forget(&v, &key, "shop-123", &current).unwrap();
        assert!(matches!(load(&v, &key, "shop-123"), Err(MISSING_HTTP)));
        store(&v,&key,"shop-123",&mut json!({"httpSession":[{"value":"one"}]})).unwrap();
        lifecycle::atomic(&v,||{
            allow_independent_accounts(&v)?;
            store(&v,&other,"shop-123",&mut json!({"httpSession":[{"value":"two"}]}))
        }).unwrap();
        assert_eq!(load(&v,&key,"shop-123").unwrap().state[0]["value"],"one");
        assert_eq!(load(&v,&other,"shop-123").unwrap().state[0]["value"],"two");
        forget(&v, &key, "shop-123", &current).unwrap();
    }
}
