//! Only a successful app-managed login or explicit session check can write this table.
use super::*;
const MISSING_HTTP: &str = "pdd_http_session_required";

fn exists(v: &Vault) -> Result<bool> {
    Ok(v.1.query(c"SELECT 1 FROM sqlite_master WHERE type='table' AND name='pdd_http_sessions'", &[])?.is_some())
}

pub(super) fn forget(v: &Vault, key: &str) -> Result<()> {
    if exists(v)? {
        v.1.query(c"DELETE FROM pdd_http_sessions WHERE id=?1", &[key.as_bytes()])?;
    }
    Ok(())
}

pub(super) fn store(v: &Vault, key: &str, mall: &str, result: &mut Value) -> Result<()> {
    if !valid_key(key) || !valid_id(mall) { return Err(WRONG); }
    let state = result["httpSession"].take();
    if !state.as_array().is_some_and(|a| !a.is_empty()) {
        return Err(MISSING_HTTP);
    }
    let bytes = Zeroizing::new(serde_json::to_vec(&state).map_err(|_| IO)?);
    if bytes.len() > 120_000 { return Err("session_too_large"); }
    v.1.query(c"CREATE TABLE IF NOT EXISTS pdd_http_sessions(id BLOB PRIMARY KEY,mall BLOB NOT NULL,data BLOB NOT NULL) WITHOUT ROWID",&[])?;
    v.1.query(c"INSERT INTO pdd_http_sessions(id,mall,data) VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET data=excluded.data WHERE pdd_http_sessions.mall=excluded.mall",
        &[key.as_bytes(),mall.as_bytes(),&bytes])?;
    if v.1.query(c"SELECT changes()", &[])?.as_deref().map(Vec::as_slice) != Some(b"1") {
        return Err(WRONG);
    }
    Ok(())
}

pub(super) fn load(v: &Vault,key: &str,mall: &str) -> Result<Value> {
    if !valid_key(key) || !valid_id(mall) || !exists(v)? {return Err(MISSING_HTTP)}
    let bytes=v.1.query(c"SELECT data FROM pdd_http_sessions WHERE id=?1 AND mall=?2",
        &[key.as_bytes(),mall.as_bytes()])?.ok_or(MISSING_HTTP)?;
    serde_json::from_slice(&bytes).map_err(|_| MISSING_HTTP)
}

pub(super) fn send(s: &Shop, job: &mut Value) -> Result<Value> {
    let id=s.summary["shopId"].as_str().filter(|id|valid_id(id)).ok_or(MISSING_HTTP)?;
    let v=user_vault::open(vault_root()?,false)?;
    let _binding=lifecycle::lock(&v,&s.key)?;
    let health=lifecycle::read(&v,&s.key)?;
    health.allow(false)?;
    if health.shop_id.as_deref().is_some_and(|x|x!=id){return Err(WRONG)}
    // Read the current session timestamp under the binding lock, including legacy profiles.
    let saved_at=if s.external.is_some(){
        let known=pins(&v)?;
        let (mall,at)=known.get(&s.key).ok_or(MISSING_HTTP)?;
        if mall!=id{return Err(WRONG)}
        *at
    }else{
        let rec=super::read(&v,&s.key)?;
        if rec.mall_id!=id || rec.shop!=s.name{return Err(WRONG)}
        rec.verified_at
    };
    lifecycle::check_age(saved_at)?;
    job["httpSession"]=load(&v,&s.key,id)?;
    job["shop"]=json!(s.name);
    job["shopId"]=json!(id);
    job["transport"]=json!("http");
    let response=invoke(&*job);
    job["httpSession"].take();
    let mut result=response?;
    if result.get("httpSession").is_some() || result["action"]!=job["action"] ||
        result["date"]!=job["date"] || result["target"]!=s.name || result["transport"]!="http" {
        return Err(UNKNOWN)
    }
    if result["verified"]==true {
        validate(&result,Some(&s.name),Some(id))?;
    }
    health.observe(&v,&s.key,false,&result)?;
    if result["reason"]=="login_required"{forget(&v,&s.key)?;}
    result["transport"]=json!("http");
    Ok(result)
}
