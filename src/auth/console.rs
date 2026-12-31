use super::Result;
#[cfg(unix)]
use super::storage::prompt;
#[cfg(windows)]
use std::{fs::File, io::Write, os::windows::io::AsRawHandle};
#[cfg(windows)]
use windows_sys::Win32::System::Console::*;
use zeroize::Zeroizing;
const LOCKED: &str = "vault_locked";
#[cfg(windows)]
struct Restore(File, u32);
#[cfg(windows)]
impl Drop for Restore {
    fn drop(&mut self) {
        unsafe {
            SetConsoleMode(self.0.as_raw_handle(), self.1);
        }
    }
}
// No stdin redirection, registry, environment, temporary file or web IPC.
#[cfg(windows)]
fn prompt(message: &str, minimum: usize) -> Result<Zeroizing<Vec<u8>>> {
    let input = File::options()
        .read(true)
        .write(true)
        .open("CONIN$")
        .map_err(|_| LOCKED)?;
    let mut out = File::options()
        .write(true)
        .open("CONOUT$")
        .map_err(|_| LOCKED)?;
    let handle = input.as_raw_handle();
    let mut mode = 0;
    let mut units = Zeroizing::new([0u16; 514]);
    let mut count = 0;
    unsafe {
        if GetConsoleMode(handle, &mut mode) == 0
            || SetConsoleMode(
                handle,
                (mode | ENABLE_LINE_INPUT) & !(ENABLE_ECHO_INPUT | ENABLE_PROCESSED_INPUT),
            ) == 0
        {
            return Err(LOCKED);
        }
        let _restore = Restore(input, mode);
        let wide: Vec<_> = message.encode_utf16().collect();
        let mut written = 0;
        if WriteConsoleW(
            out.as_raw_handle(),
            wide.as_ptr(),
            wide.len() as _,
            &mut written,
            std::ptr::null(),
        ) == 0
        {
            return Err(LOCKED);
        }
        if ReadConsoleW(
            handle,
            units.as_mut_ptr().cast(),
            units.len() as _,
            &mut count,
            std::ptr::null(),
        ) == 0
        {
            return Err(LOCKED);
        }
        let _ = out.write_all(b"\r\n");
    }
    let line = &units[..count as usize];
    let raw = line
        .strip_suffix(&[13, 10])
        .or_else(|| line.strip_suffix(&[13]))
        .ok_or("console_input_incomplete")?;
    let key = Zeroizing::new(String::from_utf16(raw).map_err(|_| LOCKED)?);
    if !(minimum..=512).contains(&key.len())
        || (minimum == 16 && key.trim() != key.as_str())
        || key.chars().any(char::is_control)
    {
        return Err("invalid_passphrase");
    }
    Ok(Zeroizing::new(key.as_bytes().to_vec()))
}
pub(super) fn unlock(init: bool) -> Result<Zeroizing<Vec<u8>>> {
    let key = prompt("OmniShop CLI | 本地加密库口令（16-512 字节，输入不显示）: ", 16)?;
    if init && key != prompt("再次输入新口令: ", 16)? {
        return Err("confirmation_mismatch");
    }
    Ok(key)
}
pub(super) fn login_field(message: &str) -> Result<Zeroizing<String>> {
    let bytes = prompt(message, 1).map_err(|_| "login_input_invalid")?;
    Ok(Zeroizing::new(
        std::str::from_utf8(&bytes).map_err(|_| LOCKED)?.to_owned(),
    ))
}

// Only the local hidden console handles secrets. Never accept credentials as CLI arguments.
pub(super) fn account_password(platform: super::Platform) -> Result<(String, String)> {
    let label = platform.label();
    let invalid = "account_input_invalid";
    let user = login_field(&format!("{label}登录账号（不回显，q 取消）> ")).map_err(|_| invalid)?;
    let name = user.trim();
    if name.eq_ignore_ascii_case("q") { return Err("cancelled"); }
    if name.is_empty() || name.len() > 254 || name.chars().any(char::is_whitespace) {
        return Err(invalid);
    }
    let pass = login_field(&format!("{label}密码（不回显）> ")).map_err(|_| invalid)?;
    Ok((name.to_owned(), pass.to_string()))
}
