//! Keep the CLI, SQLCipher DLL, account vault and Node workers in their normal
//! locations. Forward arguments without a shell, including spaces and Unicode.
use std::{
    env,
    io::{self, IsTerminal, Write},
    process::{Command, Stdio},
};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetConsoleOutputCP() -> u32;
}

fn run() -> io::Result<i32> {
    let exe = env::current_exe()?
        .with_file_name("item223-http")
        .join("r2")
        .join("standard")
        .join("shop-data.exe");
    let mut child = Command::new(exe);
    child.args(env::args_os().skip(1));
    // Windows PowerShell 5.1 decodes native pipelines with the console code
    // page. Escapes keep JSON lossless without changing the user's console.
    let cp = unsafe { GetConsoleOutputCP() };
    if io::stdout().is_terminal() || cp == 65001 || cp == 0 {
        return Ok(child.status()?.code().unwrap_or(1));
    }
    let out = child
        .stdin(Stdio::inherit())
        .stderr(Stdio::inherit())
        .output()?;
    let mut stdout = io::stdout().lock();
    if out.stdout.first() == Some(&b'{') {
        let text = std::str::from_utf8(&out.stdout).map_err(io::Error::other)?;
        let mut buf = io::BufWriter::new(&mut stdout);
        for unit in text.encode_utf16() {
            if unit < 128 {
                buf.write_all(&[unit as u8])?;
            } else {
                write!(buf, "\\u{unit:04x}")?;
            }
        }
        buf.flush()?;
    } else {
        stdout.write_all(&out.stdout)?;
    }
    Ok(out.status.code().unwrap_or(1))
}

fn main() {
    match run() {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("Cannot run item223-http/r2/standard/shop-data.exe: {e}");
            std::process::exit(1);
        }
    }
}
