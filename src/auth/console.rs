#[cfg(unix)]
use super::storage::prompt;
use super::Result;
#[cfg(windows)]
use std::{fs::File, io::Write, os::windows::io::AsRawHandle};
#[cfg(windows)]
use windows_sys::Win32::System::Console::*;
use zeroize::Zeroizing;
#[cfg(windows)]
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
    let key = prompt(
        "OmniShop CLI | 本地加密库口令（16-512 字节，输入不显示）: ",
        16,
    )?;
    if init && key != prompt("再次输入新口令: ", 16)? {
        return Err("confirmation_mismatch");
    }
    Ok(key)
}
// Echo is restricted to the user's interactive terminal, never a redirected stream.
use crossterm::{
    cursor::MoveToColumn,
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
    style::Print,
    terminal::{self, Clear, ClearType},
};
use std::io::{self, IsTerminal};
use unicode_width::UnicodeWidthChar;

struct LoginTerminal;

impl Drop for LoginTerminal {
    fn drop(&mut self) {
        // Clear even when the password was visible and the user cancelled.
        let _ = execute!(io::stderr(), MoveToColumn(0), Clear(ClearType::CurrentLine));
        let _ = terminal::disable_raw_mode();
    }
}

struct LoginField {
    text: Zeroizing<String>,
    cursor: usize,
    password: bool,
    masked: bool,
}

impl LoginField {
    fn new(password: bool) -> Self {
        Self {
            text: Zeroizing::new(String::with_capacity(512)),
            cursor: 0,
            password,
            masked: password,
        }
    }

    // Keep the value on a single line so clearing it never leaves a wrapped password.
    fn view(&self, columns: usize) -> (Zeroizing<String>, u16) {
        let display = |c| if self.masked { '*' } else { c };
        let width = |c| UnicodeWidthChar::width(display(c)).unwrap_or(0);
        let mut start = self.cursor;
        let mut column = 0;
        for (i, c) in self.text[..self.cursor].char_indices().rev() {
            if column + width(c) > columns {
                break;
            }
            start = i;
            column += width(c);
        }
        let mut line = Zeroizing::new(String::with_capacity(self.text.len()));
        let mut used = 0;
        for c in self.text[start..].chars() {
            used += width(c);
            if used > columns {
                break;
            }
            line.push(display(c));
        }
        (line, column as u16)
    }

    fn edit(&mut self, key: KeyEvent) -> Result<bool> {
        use KeyCode::*;
        if key.kind == KeyEventKind::Release {
            return Ok(false);
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            Esc => return Err("cancelled"),
            Char('c' | 'C') if ctrl => return Err("cancelled"),
            Enter if !self.text.is_empty() => return Ok(true),
            F(2) if self.password && key.kind == KeyEventKind::Press => self.masked = !self.masked,
            Home => self.cursor = 0,
            End => self.cursor = self.text.len(),
            Left | Backspace if self.cursor > 0 => {
                self.cursor = self.text[..self.cursor]
                    .char_indices()
                    .next_back()
                    .unwrap()
                    .0;
                if key.code == Backspace {
                    self.text.remove(self.cursor);
                }
            }
            Right if self.cursor < self.text.len() => {
                self.cursor += self.text[self.cursor..].chars().next().unwrap().len_utf8();
            }
            Delete if self.cursor < self.text.len() => {
                self.text.remove(self.cursor);
            }
            Char(c) if !ctrl && !c.is_control() => {
                if self.text.len() + c.len_utf8() > 512 {
                    return Err("account_input_invalid");
                }
                self.text.insert(self.cursor, c);
                self.cursor += c.len_utf8();
            }
            _ => {}
        }
        Ok(false)
    }
}

pub(super) fn login_field(label: &str, password: bool) -> Result<Zeroizing<String>> {
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return Err("interactive_required");
    }
    let hint = if password {
        "F2 显示或隐藏密码，Esc 取消"
    } else {
        "q 取消"
    };
    eprintln!("  {label}（{hint}）");
    terminal::enable_raw_mode().map_err(|_| "interactive_required")?;
    let _terminal = LoginTerminal;
    let mut field = LoginField::new(password);
    let mut out = io::stderr().lock();
    loop {
        let cols = terminal::size().map_err(|_| "interactive_required")?.0;
        if cols < 4 {
            return Err("interactive_required");
        }
        let (line, cursor) = field.view((cols - 3) as usize);
        execute!(
            out,
            MoveToColumn(0),
            Clear(ClearType::CurrentLine),
            Print("> "),
            Print(line.as_str()),
            MoveToColumn(2 + cursor)
        )
        .map_err(|_| "interactive_required")?;
        if let Event::Key(key) = event::read().map_err(|_| "interactive_required")? {
            if field.edit(key)? {
                return Ok(field.text);
            }
        }
    }
}

pub(super) fn account_password(platform: super::Platform) -> Result<(String, String)> {
    let label = platform.label();
    let user = login_field(&format!("{label}登录账号"), false)?;
    let name = user.trim();
    if name.eq_ignore_ascii_case("q") {
        return Err("cancelled");
    }
    if name.is_empty() || name.len() > 254 || name.chars().any(char::is_whitespace) {
        return Err("account_input_invalid");
    }
    let pass = login_field(&format!("{label}密码"), true)?;
    Ok((name.to_owned(), pass.to_string()))
}

// 旺店通（慧策）账号密码登录有三个输入项：卖家账号（主账号）、用户账号
// （登录名/手机号）和用户密码。两个账号可见，密码默认掩码，F2 切换显示。三项均不落盘。
pub(super) fn wangdiantong_password() -> Result<(String, String, String)> {
    let invalid = "account_input_invalid";
    let field = |label: &str| -> Result<String> {
        let raw = login_field(label, false)?;
        let value = raw.trim();
        if value.eq_ignore_ascii_case("q") {
            return Err("cancelled");
        }
        if value.is_empty() || value.len() > 254 || value.chars().any(char::is_whitespace) {
            return Err(invalid);
        }
        Ok(value.to_owned())
    };
    let seller = field("旺店通卖家账号（主账号）")?;
    let user = field("旺店通用户账号（登录名/手机号）")?;
    let pass = login_field("旺店通用户密码", true)?;
    Ok((seller, user, pass.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_visibility_and_editing() {
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        let mut field = LoginField::new(true);
        for c in "a店c".chars() {
            field.edit(key(KeyCode::Char(c))).unwrap();
        }
        assert_eq!(field.view(10).0.as_str(), "***");
        field.edit(key(KeyCode::F(2))).unwrap();
        assert_eq!(field.view(10).0.as_str(), "a店c");
        assert_eq!(field.view(3).0.as_str(), "店c");
        assert_eq!(field.view(3).1, 3);
        field.edit(key(KeyCode::Left)).unwrap();
        field.edit(key(KeyCode::Backspace)).unwrap();
        field.edit(key(KeyCode::F(2))).unwrap();
        assert_eq!(field.view(10).0.as_str(), "**");
        assert!(field.edit(key(KeyCode::Enter)).unwrap());
        assert_eq!(field.text.as_str(), "ac");
        let mut account = LoginField::new(false);
        account.edit(key(KeyCode::Char('店'))).unwrap();
        assert_eq!(account.view(10).0.as_str(), "店");
        assert_eq!(account.edit(key(KeyCode::Esc)), Err("cancelled"));
    }
}
