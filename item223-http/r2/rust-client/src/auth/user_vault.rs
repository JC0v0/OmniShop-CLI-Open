//! The key belongs to the interactive Windows user. No machine-wide fallback.
use super::*;
use std::{
    io::{Read, Write},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};

const BAD: &str = "windows_key_unavailable";
fn transform(source: &[u8], protect: bool) -> Result<Zeroizing<Vec<u8>>> {
    if source.is_empty() || source.len() > 8192 {
        return Err(BAD);
    }
    let input = CRYPT_INTEGER_BLOB {
        cbData: source.len() as _,
        pbData: source.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    // Both APIs allocate the result with LocalAlloc. Copy it into zeroizing
    // memory and erase the Windows allocation before handing it back.
    unsafe {
        let ok = if protect {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pbData.is_null() {
            return Err(BAD);
        }
        let bytes = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let value = Zeroizing::new(bytes.to_vec());
        bytes.zeroize();
        LocalFree(output.pbData.cast());
        Ok(value)
    }
}
pub(super) fn open(root: PathBuf, create: bool) -> Result<Vault> {
    if !create && !root.try_exists().map_err(|_| IO)? {
        return Err(MISSING);
    }
    let _root = windows::private(&root, true, create)?;
    let path = root.join("sealed.key");
    let dir = root.join("store");
    let has_db = dir.join("accounts.db").try_exists().map_err(|_| IO)?;
    let key = if path.try_exists().map_err(|_| IO)? {
        let mut wrapped = Vec::new();
        windows::private(&path, false, false)?
            .take(8193)
            .read_to_end(&mut wrapped)
            .map_err(|_| IO)?;
        transform(&wrapped, false)?
    } else {
        if has_db || !create || dir.try_exists().map_err(|_| IO)? {
            return Err(BAD);
        }
        let mut secret = Zeroizing::new(vec![0; 32]);
        getrandom::fill(&mut secret).map_err(|_| IO)?;
        let wrapped = transform(&secret, true)?;
        let mut out = windows::private(&path, false, true)?;
        out.write_all(&wrapped)
            .and_then(|_| out.sync_all())
            .map_err(|_| IO)?;
        secret
    };
    if key.len() != 32 {
        return Err(BAD);
    }
    if !create && !has_db {
        return Err(MISSING);
    }
    Vault::open(dir, &key, !has_db)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restart_without_prompt_and_no_key_replacement() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("sessions");
        let v = open(root.clone(), true).unwrap();
        v.1.check().unwrap();
        drop(v);
        let v = open(root.clone(), false).unwrap();
        v.1.check().unwrap();
        drop(v);
        let file = root.join("store/accounts.db");
        let before = fs::read(&file).unwrap();
        fs::remove_file(root.join("sealed.key")).unwrap();
        assert!(matches!(open(root.clone(), true), Err(BAD)));
        assert!(!root.join("sealed.key").exists());
        assert_eq!(fs::read(&file).unwrap(), before);
    }
}
