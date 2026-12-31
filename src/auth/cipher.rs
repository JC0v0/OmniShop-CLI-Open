//! SQLCipher only. No system SQLite fallback, no key text in SQL statements.
use super::{storage::regular, Result, IO};
use sha2::{Digest, Sha256};
use std::{
    ffi::{c_char, c_void, CStr, CString},
    fs::File,
    io::Read,
    path::Path,
    ptr::{null, null_mut},
    sync::{Mutex, OnceLock},
};
#[cfg(windows)]
use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt};
#[cfg(windows)]
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use zeroize::Zeroizing;
const SUMS: &str = include_str!("../../native/SHA256SUMS");
#[cfg(windows)]
const LIB: &str = "e_sqlcipher.dll";
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const LIB: &str = "libsqlcipher-linux-x64.so";
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
const LIB: &str = "libsqlcipher-linux-arm64.so";
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
const LIB: &str = "libsqlcipher-macos-x64.dylib";
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const LIB: &str = "libsqlcipher-macos-arm64.dylib";
const DRIVER: &str = "sqlcipher_unavailable";
const BAD: &str = "unlock_failed_or_corrupt";
const LOCKED: &str = "vault_locked";
const FILE: &str = "accounts.db";
type Ptr = *mut c_void;
// Retain the validated module for the entire process.
unsafe fn symbol(module: Ptr, name: &CStr) -> Result<Ptr> {
    #[cfg(windows)]
    let address = GetProcAddress(module, name.as_ptr().cast()).ok_or(DRIVER)? as Ptr;
    #[cfg(unix)]
    let address = libc::dlsym(module, name.as_ptr());
    if address.is_null() { Err(DRIVER) } else { Ok(address) }
}
macro_rules! functions {
    ($($name:ident: ($($arg:ty),*) -> $out:ty),+ $(,)?)=>{
        struct Api {$( $name:unsafe extern "C" fn($($arg),*)->$out, )+}
        unsafe fn resolve(module:Ptr)->Result<Api>{
            Ok(Api{$($name:std::mem::transmute::<Ptr,unsafe extern "C" fn($($arg),*)->$out>(symbol(module,CStr::from_bytes_with_nul_unchecked(concat!(stringify!($name),"\0").as_bytes()))?),)+})
        }
    }
}
functions! {
 sqlite3_shutdown:()->i32,
 sqlite3_open_v2:(*const c_char,*mut Ptr,i32,*const c_char)->i32,
 sqlite3_close_v2:(Ptr)->i32,sqlite3_key:(Ptr,*const c_void,i32)->i32,
 sqlite3_busy_timeout:(Ptr,i32)->i32,
 sqlite3_prepare_v2:(Ptr,*const c_char,i32,*mut Ptr,*mut *const c_char)->i32,
 sqlite3_bind_blob:(Ptr,i32,*const c_void,i32,Option<unsafe extern "C" fn(Ptr)>)->i32,
 sqlite3_step:(Ptr)->i32,sqlite3_finalize:(Ptr)->i32,
 sqlite3_column_blob:(Ptr,i32)->*const u8,sqlite3_column_bytes:(Ptr,i32)->i32,
}
fn api() -> Result<&'static Api> {
    static API: OnceLock<Result<Api>> = OnceLock::new();
    API.get_or_init(|| {
        let dll = crate::runtime::root().map_err(|_| DRIVER)?.join("native").join(LIB);
        regular(&dll, false).map_err(|_| DRIVER)?;
        let mut options = File::options();
        options.read(true);
        #[cfg(windows)]
        options.share_mode(1);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NOFOLLOW);
        let mut guard = options.open(&dll).map_err(|_| DRIVER)?;
        let mut h = Sha256::new();
        std::io::copy(&mut guard, &mut h).map_err(|_| DRIVER)?;
        let entry = format!("{:x}  {}", h.finalize(), LIB);
        if !SUMS.lines().any(|line| line == entry) { return Err(DRIVER); }
        #[cfg(windows)]
        let module = {
            let path: Vec<u16> = dll.as_os_str().encode_wide().chain(Some(0)).collect();
            unsafe { LoadLibraryExW(path.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) }
        };
        #[cfg(unix)]
        let module = {
            let path = CString::new(dll.as_os_str().as_encoded_bytes()).map_err(|_| DRIVER)?;
            unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) }
        };
        if module.is_null() { return Err(DRIVER); }
        unsafe { resolve(module) }
    })
    .as_ref()
    .map_err(|e| *e)
}
// sqlite3_shutdown must not race any open, close, or active connection.
static CONNECTIONS: Mutex<usize> = Mutex::new(0);
pub(super) struct Db {
    api: &'static Api,
    handle: Ptr,
}
impl Drop for Db {
    fn drop(&mut self) {
        let mut count = CONNECTIONS.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            (self.api.sqlite3_close_v2)(self.handle);
            *count -= 1;
            if *count == 0 { (self.api.sqlite3_shutdown)(); }
        }
    }
}
struct Statement<'a>(&'a Db, Ptr);
impl Drop for Statement<'_> {
    fn drop(&mut self) {
        unsafe {
            (self.0.api.sqlite3_finalize)(self.1);
        }
    }
}
impl Db {
    fn connect(path: &Path, key: &[u8], create: bool) -> Result<Self> {
        if !(16..=512).contains(&key.len()) {
            return Err(LOCKED);
        }
        let api = api()?;
        let mut handle = null_mut();
        let path = CString::new(path.to_str().ok_or(IO)?).map_err(|_| IO)?;
        unsafe {
            let mut count = CONNECTIONS.lock().map_err(|_| DRIVER)?;
            let result = (api.sqlite3_open_v2)(
                path.as_ptr(),
                &mut handle,
                if create { 6 } else { 2 },
                null(),
            );
            if handle.is_null() {
                if *count == 0 { (api.sqlite3_shutdown)(); }
                return Err(IO);
            }
            *count += 1;
            drop(count);
            let db = Self { api, handle };
            if result != 0 || (api.sqlite3_busy_timeout)(handle, 10000) != 0 {
                return Err(IO);
            }
            if (api.sqlite3_key)(handle, key.as_ptr().cast(), key.len() as _) != 0 {
                return Err(BAD);
            }
            if !db
                .query(c"PRAGMA cipher_version", &[])?
                .is_some_and(|v| v.starts_with(b"4."))
            {
                return Err(DRIVER);
            }
            db.query(c"PRAGMA temp_store=MEMORY", &[])?;
            db.query(c"PRAGMA trusted_schema=OFF", &[])?;
            db.query(c"PRAGMA cipher_memory_security=ON", &[])?;
            if create {
                db.query(c"PRAGMA application_id=223051", &[])?;
                db.query(c"CREATE TABLE accounts (binding BLOB PRIMARY KEY, record BLOB NOT NULL) WITHOUT ROWID",&[])?;
            }
            if db
                .query(c"PRAGMA application_id", &[])?
                .as_deref()
                .map(Vec::as_slice)
                != Some(b"223051")
            {
                return Err(BAD);
            }
            db.query(c"SELECT binding FROM accounts LIMIT 0", &[])?;
            db.query(c"PRAGMA synchronous=FULL", &[])?;
            db.query(c"PRAGMA secure_delete=ON", &[])?;
            Ok(db)
        }
    }
    pub(super) fn open(root: &Path, key: &[u8], create: bool) -> Result<Self> {
        if key.is_empty() {
            return Err(LOCKED);
        }
        let file = root.join(FILE);
        if create {
            if file.try_exists().map_err(|_| IO)? {
                return Err("vault_already_exists");
            }
            // A missing database in an existing account tree is a recovery case.
            // Do not silently orphan old profiles with a new key.
            if std::fs::read_dir(root).map_err(|_| IO)?.next().is_some() {
                return Err("vault_recovery_required");
            }
            let temp = tempfile::NamedTempFile::new_in(root)
                .map_err(|_| IO)?
                .into_temp_path();
            drop(Self::connect(&temp, key, true)?);
            temp.persist_noclobber(&file).map_err(|_| IO)?;
        }
        if !file.try_exists().map_err(|_| IO)? {
            return Err("vault_not_initialized");
        }
        regular(&file, false)?;
        let mut header = [0u8; 16];
        File::open(&file)
            .and_then(|mut f| f.read_exact(&mut header))
            .map_err(|_| BAD)?;
        if &header == b"SQLite format 3\0" {
            return Err("plaintext_database_rejected");
        }
        for suffix in ["-journal", "-shm", "-wal"] {
            let p = root.join(format!("{FILE}{suffix}"));
            if p.try_exists().map_err(|_| IO)? {
                regular(&p, false)?;
            }
        }
        Self::connect(&file, key, false)
    }
    // SQLITE_STATIC bindings live until Statement drops, including on errors.
    pub(super) fn query(&self, sql: &CStr, params: &[&[u8]]) -> Result<Option<Zeroizing<Vec<u8>>>> {
        let a = self.api;
        let mut raw = null_mut();
        unsafe {
            if (a.sqlite3_prepare_v2)(self.handle, sql.as_ptr(), -1, &mut raw, null_mut()) != 0 {
                return Err(BAD);
            }
            let stmt = Statement(self, raw);
            for (i, b) in params.iter().enumerate() {
                if (a.sqlite3_bind_blob)(
                    stmt.1,
                    i as i32 + 1,
                    b.as_ptr().cast(),
                    b.len() as _,
                    None,
                ) != 0
                {
                    return Err(IO);
                }
            }
            match (a.sqlite3_step)(stmt.1) {
                101 => Ok(None),
                100 => {
                    let p = (a.sqlite3_column_blob)(stmt.1, 0);
                    let n = (a.sqlite3_column_bytes)(stmt.1, 0);
                    if p.is_null() || !(1..=131072).contains(&n) {
                        return Err(BAD);
                    }
                    Ok(Some(Zeroizing::new(
                        std::slice::from_raw_parts(p, n as usize).to_vec(),
                    )))
                }
                _ => Err(BAD),
            }
        }
    }
    pub(super) fn read(&self, binding: &str) -> Result<Option<Zeroizing<Vec<u8>>>> {
        self.query(
            c"SELECT record FROM accounts WHERE binding=?1",
            &[binding.as_bytes()],
        )
    }
    pub(super) fn save(&self, binding: &str, data: &[u8]) -> Result<()> {
        self.query(c"INSERT INTO accounts VALUES(?1,?2) ON CONFLICT(binding) DO UPDATE SET record=excluded.record",&[binding.as_bytes(),data])?;
        Ok(())
    }
    pub(super) fn check(&self)->Result<()> {
        if self.query(c"PRAGMA integrity_check",&[])?.as_deref().map(Vec::as_slice)!=Some(b"ok") { return Err(BAD) }
        Ok(())
    }
    pub(super) fn transfer(&self,to:&Self,verify:bool)->Result<()> {
        self.check()?;
        let mut cursor=Vec::new();
        while let Some(binding)=self.query(c"SELECT binding FROM accounts WHERE binding>?1 ORDER BY binding LIMIT 1",&[&cursor])? {
            let k=std::str::from_utf8(&binding).map_err(|_|BAD)?;
            if !super::valid_key(k){return Err(BAD)}
            let data=self.read(k)?.ok_or(BAD)?;
            let r:super::Record=serde_json::from_slice(&data).map_err(|_|BAD)?;
            if r.subject.key()?!=k || !super::safe_profile(&r.profile) || r.revision==0{return Err(BAD)}
            if verify {
                if to.read(k)?.ok_or(BAD)?.as_slice()!=data.as_slice(){return Err(BAD)}
            }else{to.save(k,&data)?;}
            cursor=binding.to_vec();
        }
        if self.query(c"SELECT count(*) FROM accounts",&[])?!=to.query(c"SELECT count(*) FROM accounts",&[])?{return Err(BAD)}
        to.check()
    }
    #[cfg(test)]
    pub(super) fn version(&self) -> String {
        String::from_utf8(
            self.query(c"PRAGMA cipher_version", &[])
                .unwrap()
                .unwrap()
                .to_vec(),
        )
        .unwrap()
    }
}
