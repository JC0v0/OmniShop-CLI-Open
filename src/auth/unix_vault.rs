//! SQLCipher passphrase entered on the controlling terminal, never stored on disk.
use super::*;

thread_local! {
    static PASSWORD: std::cell::RefCell<Option<Zeroizing<Vec<u8>>>> = const { std::cell::RefCell::new(None) };
}

pub(super) fn open(root: PathBuf, create: bool) -> Result<Vault> {
    if !create && !root.try_exists().map_err(|_| IO)? { return Err(MISSING); }
    let _guard = storage::private(&root, true, create)?;
    let dir = root.join("store");
    if root.join("sealed.key").try_exists().map_err(|_| IO)? { return Err("windows_key_unavailable"); }
    let exists = dir.join("accounts.db").try_exists().map_err(|_| IO)?;
    if !exists && !create { return Err(MISSING); }
    PASSWORD.with(|slot| {
        let mut cached = slot.borrow_mut();
        if let Some(key) = cached.as_ref() {
            return Vault::open(dir, key, !exists);
        }
        #[cfg(not(test))]
        let key = console::unlock(!exists)?;
        #[cfg(test)]
        let key = {
            let mut key = Zeroizing::new(vec![0; 32]);
            getrandom::fill(&mut key).map_err(|_| IO)?;
            key
        };
        let vault = Vault::open(dir, &key, !exists)?;
        *cached = Some(key);
        Ok(vault)
    })
}
