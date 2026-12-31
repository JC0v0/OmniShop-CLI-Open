//! These tests use disposable synthetic trees and an in-process trust boundary.
//! The child is the Rust test binary, never a production CLI or browser.
use super::*;

fn subject() -> TestProvider {
    TestProvider::new(Platform::Douyin, "synthetic-store", "synthetic-user")
}
fn locate(v: &Vault, k: &str) -> Result<PathBuf> {
    let lock = v.lock(k, false)?;
    let record = lock.record()?;
    lock.bound_profile(&record)
}
fn status(v: &Vault, k: &str) -> Value {
    v.command(&Command::Auth(AuthCommand::Status { scope: None }), Some(k))
        .unwrap()
}
struct Changed(TestProvider);
impl Provider for Changed {
    fn platform(&self) -> Platform {
        self.0.platform()
    }
    fn login(&self, path: &Path) -> Result<Verified> {
        let mut proof = self.0.login(path)?;
        let a = proof.cache.as_mut().unwrap();
        a.token.push_str("-rotated");
        a.refresh.as_mut().unwrap().push_str("-rotated");
        Ok(proof)
    }
}
struct Incomplete(bool);
impl Provider for Incomplete {
    fn platform(&self) -> Platform {
        Platform::Douyin
    }
    fn login(&self, path: &Path) -> Result<Verified> {
        assert!(path.read_dir().unwrap().next().is_none());
        if self.0 {
            return Err("login_interrupted");
        }
        Ok(Verified {
            subject: subject().subject,
            display: String::new(),
            cache: Some(access()),
        })
    }
}

fn child_check(phase: &str) {
    let mut key = Zeroizing::new(vec![0; 32]);
    std::io::stdin().read_exact(&mut key).unwrap();
    let root = std::env::current_dir().unwrap().join("vault");
    let v = Vault::open(root.clone(), &key, false).unwrap();
    drop(key);
    let provider = subject();
    let k = provider.subject.key().unwrap();
    if phase == "removed" {
        assert!(matches!(locate(&v, &k), Err(REVOKED)));
        assert_eq!(status(&v, &k)["profile"], "unbound");
        assert_eq!(
            v.authorized(&k, &provider, "daily.core", |_| Ok(())),
            Err(REVOKED)
        );
        return;
    }
    let path = locate(&v, &k).unwrap();
    assert!(path.parent() == Some(root.join(&k).as_path()));
    let before = phase == "original";
    let pref: Value =
        serde_json::from_slice(&fs::read(path.join("Default/Preferences")).unwrap()).unwrap();
    assert_eq!(
        pref["test_generation"],
        if before {
            "same-display-label"
        } else {
            "renamed"
        }
    );
    let row = status(&v, &k);
    assert_eq!(row["profile"], "bound");
    assert_eq!(row["binding"], k);
    assert_eq!(row["revision"], if before { 1 } else { 2 });
    let record = v.lock(&k, false).unwrap().record().unwrap();
    let cache = record.cache.as_ref().unwrap();
    assert!(cache.refresh.as_ref().unwrap().ends_with("-rotated") != before);
    v.authorized(&k, &provider, "daily.core", |token| {
        assert!(token.ends_with("-rotated") != before);
        Ok(())
    })
    .unwrap();
}

#[test]
fn relocate_across_processes_and_rotate_only_after_proof() {
    if let Ok(phase) = std::env::var("XSF_PROFILE_TEST_PHASE") {
        return child_check(&phase);
    }
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("vault");
    let key = secret();
    let check = |phase: &str| {
        let mut child = Child::new(std::env::current_exe().unwrap())
            .current_dir(temp.path())
            .args([
                "--exact",
                "auth::tests::profile_tests::relocate_across_processes_and_rotate_only_after_proof",
            ])
            .env("XSF_PROFILE_TEST_PHASE", phase)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(&key).unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed")
        );
        println!("fresh process verified phase {phase}");
    };
    let v = Vault::open(root.clone(), &key, true).unwrap();
    let p = subject();
    assert!(matches!(
        v.login(&Incomplete(false), None),
        Err(PROFILE_INVALID)
    ));
    let id = add(&v, &p);
    let original = locate(&v, &id).unwrap();
    let prefs = fs::read(original.join("Default/Preferences")).unwrap();
    let db = root.join("accounts.db");
    let before = fs::read(&db).unwrap();
    assert!(matches!(
        v.login(&Incomplete(true), Some(&id)),
        Err("login_interrupted")
    ));
    assert!(matches!(
        v.login(&Incomplete(false), Some(&id)),
        Err(PROFILE_INVALID)
    ));
    for (s, a) in [
        ("wrong-store", "synthetic-user"),
        ("synthetic-store", "wrong-account"),
        ("synthetic-store", ""),
    ] {
        let wrong = TestProvider::new(Platform::Douyin, s, a);
        assert!(matches!(v.login(&wrong, Some(&id)), Err(WRONG | UNKNOWN)));
    }
    assert!(root.read_dir().unwrap().all(|e| !e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with("profile-")));
    unchanged(&db, &before);
    unchanged(&original.join("Default/Preferences"), &prefs);
    drop(v);
    check("original");
    let v = Vault::open(root.clone(), &key, false).unwrap();
    let mut updated = subject();
    updated.display = "renamed".into();
    let res = v.login(&Changed(updated), Some(&id)).unwrap();
    assert_eq!(res["binding"], id);
    assert!(!original.exists());
    let current = locate(&v, &id).unwrap();
    assert_ne!(original, current);
    drop(v);
    check("rotated");
    let v = Vault::open(root, &key, false).unwrap();
    v.command(
        &Command::Auth(AuthCommand::Remove { confirm: true }),
        Some(&id),
    )
    .unwrap();
    assert!(!current.exists());
    drop(v);
    check("removed");
}

#[test]
fn swapped_profile_is_not_opened_or_deleted_and_http_never_falls_back() {
    let temp = tempfile::tempdir().unwrap();
    let v = Vault::open(temp.path().join("vault"), &secret(), true).unwrap();
    let a = add(&v, &subject());
    let other = TestProvider::new(Platform::Douyin, "synthetic-store", "sibling");
    let b = add(&v, &other);
    let pa = locate(&v, &a).unwrap();
    let pb = locate(&v, &b).unwrap();
    let moved = temp.path().join("saved");
    fs::rename(&pa, &moved).unwrap();
    fs::rename(&pb, &pa).unwrap();
    assert!(matches!(locate(&v, &a), Err(PROFILE_INVALID)));
    assert_eq!(status(&v, &a)["profile"], "unverified");
    assert!(matches!(
        v.login(&Incomplete(true), Some(&a)),
        Err(PROFILE_INVALID)
    ));
    assert!(matches!(
        v.command(
            &Command::Auth(AuthCommand::Remove { confirm: true }),
            Some(&a)
        ),
        Err("revoked_profile_unverified")
    ));
    assert!(pa.join("Default/Preferences").exists());
    assert_eq!(status(&v, &a)["http"], "revoked");
    fs::rename(&pa, &pb).unwrap();
    fs::rename(&moved, &pa).unwrap();
    v.command(
        &Command::Auth(AuthCommand::Remove { confirm: true }),
        Some(&a),
    )
    .unwrap();
    assert!(!pa.exists());
    assert_eq!(locate(&v, &b).unwrap(), pb);
    assert_eq!(status(&v, &b)["http"], "valid");
}
