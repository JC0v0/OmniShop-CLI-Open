//! POSIX counterparts to the Windows storage and console adapters.
use super::{Result, IO};
use std::{
    fs::{DirBuilder, File},
    io::{BufRead, BufReader, Read, Write},
    os::unix::{fs::{DirBuilderExt, MetadataExt, OpenOptionsExt}, io::AsRawFd},
    path::Path,
};
use zeroize::Zeroizing;

const PRIVATE: &str = "private_directory_required";

#[derive(serde::Serialize, serde::Deserialize, Eq, PartialEq, Clone)]
pub(super) struct DirectoryId(u64, u64);

pub(super) fn regular(path: &Path, dir: bool) -> Result<()> {
    let m = path.symlink_metadata().map_err(|_| PRIVATE)?;
    let valid = if dir { m.is_dir() } else { m.is_file() && m.nlink() == 1 };
    if valid {
        Ok(())
    } else {
        Err(PRIVATE)
    }
}

pub(super) fn directory_id(path: &Path) -> Result<DirectoryId> {
    regular(path, true)?;
    let m = path.symlink_metadata().map_err(|_| PRIVATE)?;
    Ok(DirectoryId(m.dev(), m.ino()))
}

pub(super) fn private_root(path: &Path) -> Result<()> {
    private(path, true, true).map(drop)
}

pub(super) fn private(path: &Path, dir: bool, create: bool) -> Result<File> {
    if !path.is_absolute() { return Err(PRIVATE); }
    let mut opts = File::options();
    opts.read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    if dir {
        if create {
            if let Err(e) = DirBuilder::new().mode(0o700).create(path) {
                if e.kind() != std::io::ErrorKind::AlreadyExists { return Err(PRIVATE); }
            }
        }
        opts.custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW);
    } else if create {
        opts.write(true).create_new(true).mode(0o600);
    }
    let f = opts.open(path).map_err(|_| PRIVATE)?;
    let m = f.metadata().map_err(|_| PRIVATE)?;
    if m.uid() != unsafe { libc::geteuid() } || m.mode() & 0o077 != 0
        || m.is_dir() != dir || (!dir && (!m.is_file() || m.nlink() != 1)) {
        return Err(PRIVATE);
    }
    Ok(f)
}

pub(super) fn stdin_is_pipe() -> bool {
    unsafe {
        let mut stat = std::mem::zeroed();
        libc::fstat(libc::STDIN_FILENO, &mut stat) == 0 && stat.st_mode & libc::S_IFMT == libc::S_IFIFO
    }
}

pub(super) fn prompt(message: &str, minimum: usize) -> Result<Zeroizing<Vec<u8>>> {
    const LOCKED: &str = "vault_locked";
    struct Restore(File, libc::termios);
    impl Drop for Restore {
        fn drop(&mut self) {
            unsafe { libc::tcsetattr(self.0.as_raw_fd(), libc::TCSANOW, &self.1); }
            let _ = self.0.write_all(b"\n");
        }
    }
    let tty = File::options().read(true).write(true).open("/dev/tty").map_err(|_| LOCKED)?;
    let fd = tty.as_raw_fd();
    let mut original = unsafe { std::mem::zeroed::<libc::termios>() };
    if unsafe { libc::tcgetattr(fd, &mut original) } != 0 { return Err(LOCKED); }
    let mut mode = original;
    mode.c_lflag &= !(libc::ECHO | libc::ISIG);
    mode.c_lflag |= libc::ICANON;
    if unsafe { libc::tcsetattr(fd, libc::TCSAFLUSH, &mode) } != 0 { return Err(LOCKED); }
    let mut guard = Restore(tty, original);
    guard.0.write_all(message.as_bytes()).map_err(|_| IO)?;
    let mut buf = Zeroizing::new(Vec::new());
    BufReader::new((&guard.0).take(514)).read_until(b'\n', &mut buf).map_err(|_| IO)?;
    if buf.pop() != Some(b'\n') { return Err("console_input_incomplete"); }
    let text = std::str::from_utf8(&buf).map_err(|_| LOCKED)?;
    if !(minimum..=512).contains(&text.len()) || (minimum == 16 && text.trim() != text)
        || text.chars().any(char::is_control) { return Err("invalid_passphrase"); }
    Ok(buf)
}
