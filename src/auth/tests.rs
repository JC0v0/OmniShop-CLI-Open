use super::*;
use std::{
    io::{Read, Write},
    net::TcpListener,
    process::{Command as Child, Stdio},
    thread,
    time::Duration,
};
fn secret() -> Zeroizing<Vec<u8>> {
    let mut b = Zeroizing::new(vec![0; 32]);
    getrandom::fill(&mut b).unwrap();
    b
}
fn identity(p: Platform, s: &str, a: &str) -> Identity {
    Identity {
        platform: p,
        store_id: s.into(),
        account_id: a.into(),
    }
}
fn access() -> Access {
    Access {
        token: "fixture-only-access-marker".into(),
        expires: now().unwrap() + 500,
        scopes: vec!["daily.core".into()],
        refresh: Some("fixture-only-renew-marker".into()),
        refresh_until: now().unwrap() + 1000,
    }
}
struct TestProvider {
    subject: Identity,
    display: String,
    browser_only: bool,
    route: Option<reqwest::Url>,
    renew_dir: Option<PathBuf>,
}
impl TestProvider {
    fn new(p: Platform, s: &str, a: &str) -> Self {
        Self {
            subject: identity(p, s, a),
            display: "same-display-label".into(),
            browser_only: false,
            route: None,
            renew_dir: None,
        }
    }
}
impl Provider for TestProvider {
    fn platform(&self) -> Platform {
        self.subject.platform
    }
    fn login(&self, path: &Path) -> Result<Verified> {
        assert_eq!(fs::read_dir(path).unwrap().count(), 0);
        // Synthetic structure only. No live profile, browser or account material.
        fs::create_dir(path.join("Default")).unwrap();
        fs::write(path.join("Local State"), b"{\"synthetic\":true}").unwrap();
        fs::write(
            path.join("Default/Preferences"),
            serde_json::to_vec(&json!({"test_generation":self.display})).unwrap(),
        )
        .unwrap();
        Ok(Verified {
            subject: self.subject.clone(),
            display: self.display.clone(),
            cache: (!self.browser_only).then(access),
        })
    }
    fn read_route(&self, subject: &Identity, scope: &str) -> Result<reqwest::Url> {
        assert!(subject == &self.subject && scope == "daily.core");
        self.route.clone().ok_or(UNAVAILABLE)
    }
    fn renewal_allowed(&self) -> bool {
        self.renew_dir.is_some()
    }
    fn renew(&self, subject: &Identity, secret: &str) -> Result<(Identity, Access)> {
        assert!(secret == "fixture-only-renew-marker");
        assert!(subject == &self.subject);
        let dir = self.renew_dir.as_ref().unwrap();
        File::options()
            .create(true)
            .append(true)
            .open(dir.join("count"))
            .unwrap()
            .write_all(b"1")
            .unwrap();
        thread::sleep(Duration::from_millis(120));
        let mut a = access();
        a.token = "fixture-only-new-marker".into();
        Ok((self.subject.clone(), a))
    }
}
fn add(v: &Vault, p: &TestProvider) -> String {
    let x = v.login(p, None).unwrap();
    x["binding"].as_str().unwrap().to_string()
}
fn unchanged(path: &Path, before: &[u8]) {
    assert!(fs::read(path).unwrap() == before)
}
#[path = "profile_tests.rs"]
mod profile_tests;

#[test]
fn kuaishou_checks_entire_scope_sets_before_dispatch() {
    use crate::platforms::kuaishou::{DAILY, INVOICES};
    use clap::Parser;
    let all = [DAILY, INVOICES].concat();
    let tmp = tempfile::tempdir().unwrap();
    let v = Vault::open(tmp.path().join("vault"), &secret(), true).unwrap();
    let k = add(&v, &TestProvider::new(Platform::Kuaishou, "store", "account"));
    let command = |args: &[&str]| {
        let parsed = crate::args::Cli::try_parse_from(args).unwrap();
        v.command(&parsed.command, Some(&k))
    };
    let daily = ["cli", "collect", "--platform", "kuaishou", "--no-sync"];
    for retired in [&["cli", "sync"][..], &["cli", "invoices"], &["cli", "collect", "--sync"]] {
        assert!(crate::args::Cli::try_parse_from(retired).is_err());
    }
    for omitted in all.iter().copied().map(Some).chain([None]) {
        {
            let lock = v.lock(&k, false).unwrap();
            let mut r = lock.record().unwrap();
            r.cache.as_mut().unwrap().scopes = all.iter().copied()
                .filter(|s| Some(*s) != omitted).map(str::to_owned).collect();
            lock.save(&r).unwrap();
        }
        let status = command(&["cli", "auth", "status"]).unwrap();
        assert!(!status.to_string().contains("fixture-only"));
        for (key, scopes) in [("daily", DAILY), ("invoices", INVOICES)] {
            let missing = omitted.filter(|s| scopes.contains(s));
            let cap = &status["capabilities"][key];
            assert_eq!(cap["missing"], json!(missing.into_iter().collect::<Vec<_>>()));
            assert_eq!(cap["localGrantValid"], missing.is_none());
            assert_eq!(cap["dispatchAllowed"], false);
            if key=="daily" {assert_eq!(command(&daily), Err(if missing.is_none() { UNAVAILABLE } else { DENIED }));}
        }
    }
    expire(&v, &k);
    assert_eq!(command(&daily), Err(REAUTH));
    let lock = v.lock(&k, false).unwrap();
    let mut r = lock.record().unwrap();
    r.revoked = true;
    assert_eq!(r.kuaishou_preflight(DAILY, now().unwrap()), Err(REVOKED));
}

#[test]
fn encrypted_sqlite_restart_wrong_key_and_plaintext_fail_closed() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("vault");
    let key = secret();
    let v = Vault::open(root.clone(), &key, true).unwrap();
    println!("SQLCipher {}", v.1.version());
    let p = TestProvider::new(Platform::Douyin, "store-a", "sub-account-one");
    let account = add(&v, &p);
    let status = v.list(None).unwrap().to_string();
    drop(v);
    let file = root.join("accounts.db");
    let bytes = fs::read(&file).unwrap();
    assert!(bytes.len() >= 4096);
    assert!(!bytes.starts_with(b"SQLite format 3\0"));
    for marker in [
        "fixture-only-access-marker",
        "fixture-only-renew-marker",
        "same-display-label",
        "sub-account-one",
        "store-a",
    ] {
        assert!(!bytes
            .windows(marker.len())
            .any(|part| part == marker.as_bytes()));
        assert!(!status.contains(marker));
    }
    assert!(!bytes.windows(key.len()).any(|s| s == key.as_slice()));
    assert!(matches!(
        Vault::open(root.clone(), &[], false),
        Err("vault_locked")
    ));
    assert!(matches!(
        Vault::open(root.clone(), &secret(), false),
        Err("unlock_failed_or_corrupt")
    ));
    assert!(matches!(
        Vault::open(root.clone(), &secret(), true),
        Err("vault_already_exists")
    ));
    unchanged(&file, &bytes);
    let v = Vault::open(root.clone(), &key, false).unwrap();
    assert!(v.lock(&account, false).unwrap().record().unwrap().subject == p.subject);
    drop(v);
    let plain = temp.path().join("plain");
    storage::private_root(&plain).unwrap();
    let path = plain.join("accounts.db");
    let status=Child::new(if cfg!(windows) { "python.exe" } else { "python3" }).args(["-I","-c","import sqlite3,sys; db=sqlite3.connect(sys.argv[1]); db.execute('create table demo(id)'); db.close()"]).arg(&path).status().unwrap();
    assert!(status.success());
    let old = fs::read(&path).unwrap();
    assert!(old.starts_with(b"SQLite format 3\0"));
    assert!(matches!(
        Vault::open(plain, &key, false),
        Err("plaintext_database_rejected")
    ));
    unchanged(&path, &old);
    let unsafe_root = temp.path().join("unprotected");
    fs::create_dir(&unsafe_root).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&unsafe_root, fs::Permissions::from_mode(0o755)).unwrap();
    }
    assert!(storage::private_root(&unsafe_root).is_err());
}
#[test]
fn isolation_rename_conflicts_atomic_rollback_and_revocation() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("vault");
    let v = Vault::open(root.clone(), &secret(), true).unwrap();
    let mut first = TestProvider::new(Platform::Douyin, "s1", "a1");
    let k = add(&v, &first);
    let mut ids = std::collections::HashSet::from([k.clone()]);
    let mut dirs = std::collections::HashSet::new();
    for (platform, store, user) in [
        (Platform::Douyin, "s2", "a1"),
        (Platform::Douyin, "s1", "a2"),
        (Platform::Pinduoduo, "s1", "a1"),
        (Platform::Kuaishou, "s1", "a1"),
        (Platform::Wangdiantong, "s1", "a1"),
    ] {
        let p = TestProvider::new(platform, store, user);
        let other = add(&v, &p);
        assert!(ids.insert(other));
        assert!(matches!(v.login(&p, Some(&k)), Err(WRONG)));
    }
    for id in &ids {
        let r = v.lock(id, false).unwrap().record().unwrap();
        let d = root.join(id).join(r.profile);
        assert!(d.join("Default/Preferences").is_file());
        assert!(dirs.insert(d));
    }
    let file = root.join("accounts.db");
    let before = fs::read(&file).unwrap();
    assert!(matches!(v.login(&first, None), Err(CONFLICT)));
    for bad in ["", "unknown", "../same", "0"] {
        assert!(matches!(
            v.login(&TestProvider::new(Platform::Douyin, "s1", bad), Some(&k)),
            Err(UNKNOWN)
        ))
    }
    first.display = "x".repeat(70000);
    assert!(v.login(&first, Some(&k)).is_err());
    unchanged(&file, &before);
    assert!(dirs.iter().all(|d| d.exists()));
    first.display = "renamed".into();
    let updated = v.login(&first, Some(&k)).unwrap();
    assert_eq!(updated["binding"], k);
    assert_eq!(updated["revision"], 2);
    let lock = v.lock(&k, false).unwrap();
    let r = lock.record().unwrap();
    assert!(r.display == "renamed");
    let profile = lock.dir.join(&r.profile);
    drop(lock);
    let removed = v
        .command(
            &Command::Auth(AuthCommand::Remove { confirm: true }),
            Some(&k),
        )
        .unwrap();
    assert_eq!(removed["http"], "revoked");
    assert!(v.lock(&k, false).unwrap().record().unwrap().cache.is_none());
    assert!(!profile.exists());
    assert_eq!(
        v.authorized(&k, &first, "daily.core", |_| Ok(())),
        Err(REVOKED)
    );
    for id in ids.iter().filter(|id| **id != k) {
        assert!(v.lock(id, false).unwrap().record().unwrap().cache.is_some())
    }
    assert_eq!(
        v.list(None).unwrap()["accounts"].as_array().unwrap().len(),
        6
    );
}
fn expire(v: &Vault, id: &str) {
    let l = v.lock(id, false).unwrap();
    let mut r = l.record().unwrap();
    r.cache.as_mut().unwrap().expires = 1;
    l.save(&r).unwrap();
}
#[test]
fn browser_identity_is_not_an_http_grant_and_expiry_is_local() {
    let tmp = tempfile::tempdir().unwrap();
    let v = Vault::open(tmp.path().join("vault"), &secret(), true).unwrap();
    let mut p = TestProvider::new(Platform::Douyin, "s", "u");
    p.browser_only = true;
    let k = add(&v, &p);
    let status = v
        .lock(&k, false)
        .unwrap()
        .record()
        .unwrap()
        .status(&k, None, now().unwrap());
    assert_eq!(status["browser"], "login_verified");
    assert_eq!(status["http"], "not_connected");
    assert_eq!(
        v.authorized(&k, &p, "daily.core", |_| Ok(())),
        Err(UNAVAILABLE)
    );
    p.browser_only = false;
    v.login(&p, Some(&k)).unwrap();
    assert_eq!(
        v.authorized(&k, &p, "invoices.detail", |_| Ok(())),
        Err(DENIED)
    );
    assert_eq!(
        v.authorized(
            &k,
            &official::Official(Platform::Kuaishou),
            "daily.core",
            |_| Ok(())
        ),
        Err(WRONG)
    );
    let status = |scope: &str| {
        v.command(
            &Command::Auth(AuthCommand::Status {
                scope: Some(scope.into()),
            }),
            Some(&k),
        )
        .unwrap()
    };
    assert_eq!(status("daily.core")["http"], "valid");
    assert_eq!(status("invoices.detail")["http"], "insufficient_scope");
    expire(&v, &k);
    assert_eq!(status("daily.core")["http"], "expired");
    assert_eq!(v.authorized(&k, &p, "daily.core", |_| Ok(())), Err(REAUTH));
    v.login(&p, Some(&k)).unwrap();
    assert_eq!(
        v.authorized::<()>(&k, &p, "daily.core", |_| Err(DENIED)),
        Err(DENIED)
    );
    assert_eq!(v.authorized(&k, &p, "daily.core", |_| Ok(())), Err(DENIED));
    v.login(&p, Some(&k)).unwrap();
    assert_eq!(
        v.authorized::<()>(&k, &p, "daily.core", |_| Err(REAUTH)),
        Err(REAUTH)
    );
    assert_eq!(v.authorized(&k, &p, "daily.core", |_| Ok(())), Err(REAUTH));
}
#[test]
fn http_denials_update_only_this_binding_and_never_redirect() {
    let temp = tempfile::tempdir().unwrap();
    let vault = Vault::open(temp.path().join("vault"), &secret(), true).unwrap();
    let mut provider = TestProvider::new(Platform::Douyin, "s1", "a1");
    let key = add(&vault, &provider);
    let sibling = add(&vault, &TestProvider::new(Platform::Douyin, "s1", "a2"));
    for (status, reason, next) in [
        (302, "http_error", "valid"),
        (403, DENIED, "insufficient_scope"),
        (401, REAUTH, "reauthorization_required"),
    ] {
        vault.login(&provider, Some(&key)).unwrap();
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        provider.route = Some(reqwest::Url::parse(&format!("http://{addr}/read")).unwrap());
        let server = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut buffer = [0; 4096];
            let _ = socket.read(&mut buffer).unwrap();
            write!(socket,"HTTP/1.1 {status} Denied\r\nLocation: http://{addr}/different\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        });
        assert!(matches!(vault.read_authorized(&key,&provider,"daily.core"),Err(e) if e==reason));
        server.join().unwrap();
        let status = |k: &str| {
            vault
                .command(&Command::Auth(AuthCommand::Status { scope: None }), Some(k))
                .unwrap()
        };
        assert_eq!(status(&key)["http"], next);
        assert_eq!(status(&sibling)["http"], "valid");
    }
}
#[test]
fn interrupted_or_mismatched_rotation_never_reuses_old_access() {
    struct Changed;
    impl Provider for Changed {
        fn platform(&self) -> Platform {
            Platform::Douyin
        }
        fn login(&self, _: &Path) -> Result<Verified> {
            panic!("must not open login")
        }
        fn renewal_allowed(&self) -> bool {
            true
        }
        fn renew(&self, _: &Identity, _: &str) -> Result<(Identity, Access)> {
            Ok((identity(Platform::Douyin, "wrong-store", "acct"), access()))
        }
    }
    let temp = tempfile::tempdir().unwrap();
    let key = secret();
    let path = temp.path().join("vault");
    let v = Vault::open(path.clone(), &key, true).unwrap();
    let p = TestProvider::new(Platform::Douyin, "s1", "acct");
    let k = add(&v, &p);
    expire(&v, &k);
    let prior = v.lock(&k, false).unwrap().record().unwrap();
    assert_eq!(
        v.authorized(&k, &Changed, "daily.core", |_| Ok(())),
        Err(WRONG)
    );
    drop(v);
    let reopened = Vault::open(path, &key, false).unwrap();
    let current = reopened.lock(&k, false).unwrap().record().unwrap();
    assert!(
        current.subject == prior.subject && current.profile == prior.profile && current.renewing
    );
    assert_eq!(
        reopened.authorized(&k, &Changed, "daily.core", |_| Ok(())),
        Err(REAUTH)
    );
    reopened.login(&p, Some(&k)).unwrap();
    assert_eq!(
        reopened.authorized::<()>(&k, &p, "daily.core", |_| Err(REVOKED)),
        Err(REVOKED)
    );
    assert_eq!(
        reopened.authorized(&k, &p, "daily.core", |_| Ok(())),
        Err(REVOKED)
    );
}
#[test]
fn process_reopen_and_refresh_child() {
    if std::env::var_os("XSF_TEST_AUTH_CHILD").is_none() {
        return;
    }
    let mut key = Zeroizing::new(vec![0; 32]);
    std::io::stdin().read_exact(&mut key).unwrap();
    let dir = std::env::current_dir().unwrap();
    let v = Vault::open(dir.join("vault"), &key, false).unwrap();
    drop(key);
    let mut p = TestProvider::new(Platform::Douyin, "s", "a");
    p.renew_dir = Some(dir);
    let binding = p.subject.key().unwrap();
    let result = v.authorized(&binding, &p, "daily.core", |token| {
        assert!(token == "fixture-only-new-marker");
        Ok(())
    });
    assert!(result.is_ok());
}
#[test]
fn concurrent_processes_refresh_once_then_http_without_browser() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("vault");
    let key = secret();
    let p = TestProvider::new(Platform::Douyin, "s", "a");
    let v = Vault::open(root.clone(), &key, true).unwrap();
    let k = add(&v, &p);
    expire(&v, &k);
    let profile = root
        .join(&k)
        .join(v.lock(&k, false).unwrap().record().unwrap().profile);
    fs::remove_dir_all(profile).unwrap();
    drop(v);
    let mut children = vec![];
    for _ in 0..3 {
        let mut c = Child::new(std::env::current_exe().unwrap())
            .args(["--exact", "auth::tests::process_reopen_and_refresh_child"])
            .current_dir(tmp.path())
            .env("XSF_TEST_AUTH_CHILD", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        c.stdin.take().unwrap().write_all(&key).unwrap();
        children.push(c);
    }
    for c in children {
        let output = c.wait_with_output().unwrap();
        assert!(output.status.success());
        for data in [output.stdout, output.stderr] {
            assert!(!String::from_utf8_lossy(&data).contains("fixture-only"));
            assert!(!data.windows(key.len()).any(|b| b == key.as_slice()));
        }
    }
    assert_eq!(fs::read(tmp.path().join("count")).unwrap().len(), 1);
    let v = Vault::open(root, &key, false).unwrap();
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
    let addr = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buf = [0u8; 4096];
        let n = stream.read(&mut buf).unwrap();
        assert!(String::from_utf8_lossy(&buf[..n])
            .to_lowercase()
            .contains("authorization: bearer fixture-only-new-marker"));
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}")
            .unwrap();
    });
    let mut p = p;
    p.route = Some(reqwest::Url::parse(&format!("http://{addr}/read")).unwrap());
    assert!(v.read_authorized(&k, &p, "daily.core").unwrap().as_slice() == b"{}");
    server.join().unwrap();
}
