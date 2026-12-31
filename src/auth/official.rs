//! Explicit sign-in. Keep login details out of command arguments and logs.
use super::{json, storage, Path, Platform, Provider, Result, Value, Verified, IO, UNAVAILABLE};
use std::{
    path::PathBuf,
    process::{Command, Stdio},
};

pub(super) struct Official(pub Platform);

pub(super) fn open_kuaishou(remember: bool) -> Result<Value> {
    let temp;
    let _profile_guard;
    let profile = if remember {
        let path = crate::runtime::data()?.join("kuaishou-chrome-login-v1");
        _profile_guard = storage::private(&path, true, true)?;
        path
    } else {
        temp = tempfile::tempdir().map_err(|_| IO)?;
        temp.path().to_owned()
    };
    open(&profile, "https://s.kwaixiaodian.com/", !remember)?;
    Ok(json!({"platform":"kuaishou","portal":"opened","reuseBrowserProfile":remember,"verified":false}))
}

impl Provider for Official {
    fn platform(&self) -> Platform {
        self.0
    }
    fn login(&self, staging: &Path) -> Result<Verified> {
        let url = match self.0 {
            Platform::Douyin => "https://fxg.jinritemai.com/login/common",
            Platform::Pinduoduo => "https://mms.pinduoduo.com/login/",
            Platform::Kuaishou => "https://syt.kwaixiaodian.com/",
            Platform::Wangdiantong => "https://erp.huice.com/#/app/base/home",
        };
        open(staging, url, true)?;
        Err(UNAVAILABLE)
    }
}

fn open(profile: &Path, url: &str, private: bool) -> Result<()> {
    let chrome = url == "https://s.kwaixiaodian.com/" || url == "https://syt.kwaixiaodian.com/";
    #[cfg(target_os = "macos")]
    let exe = PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome");
    #[cfg(target_os = "linux")]
    let exe = PathBuf::from("/usr/bin/google-chrome");
    #[cfg(windows)]
    let exe = if chrome {
        [r"C:\Program Files\Google\Chrome\Application\chrome.exe",
         r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe"]
        .into_iter().map(PathBuf::from)
        .chain(std::env::var_os("LOCALAPPDATA").map(|p|PathBuf::from(p).join(r"Google\Chrome\Application\chrome.exe")))
        .find(|p|p.is_file()).ok_or("ks_browser")?
    } else { [
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        ]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
        .ok_or("browser_unavailable")? };
    let status = portal_command(&exe, profile, url, private)
        .status()
        .map_err(|_| if chrome { "ks_browser" } else { "browser_unavailable" })?;
    if !status.success() {
        return Err("login_interrupted");
    }
    Ok(())
}

fn portal_command(exe: &Path, profile: &Path, url: &str, private: bool) -> Command {
    let mut arg = std::ffi::OsString::from("--user-data-dir=");
    arg.push(profile);
    let mut command = Command::new(exe);
    command
            .arg(arg)
            .args([
                "--no-first-run",
                "--disable-sync",
                "--disable-background-mode",
            ]);
    if private { command.arg(if cfg!(unix) || exe.ends_with("chrome.exe") {"--incognito"} else {"--inprivate"}); }
    command.arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portal_keeps_profile_path_in_one_argument_and_separates_private_mode() {
        let profile = Path::new(r"C:\Example Data\测试店");
        for private in [false, true] {
            let command = portal_command(Path::new("msedge.exe"), profile, "https://s.kwaixiaodian.com/", private);
            let args: Vec<_> = command.get_args().collect();
            assert_eq!(args[0], r"--user-data-dir=C:\Example Data\测试店");
            assert_eq!(args.contains(&std::ffi::OsStr::new("--inprivate")), private);
            assert_eq!(args.last().unwrap().to_str(), Some("https://s.kwaixiaodian.com/"));
        }
    }
}
