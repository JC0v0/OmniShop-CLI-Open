//! Locate runtime files from the executable, never the caller's working directory.
use std::{fs, path::PathBuf};

pub(crate) fn root() -> Result<PathBuf, &'static str> {
    #[cfg(test)]
    return Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR")));

    #[cfg(not(test))]
    {
        let mut dir = std::env::current_exe().map_err(|_| "io")?;
        dir.pop();
        // Support both the installed executable and a local cargo run.
        if (dir.ends_with("debug") || dir.ends_with("release"))
            && dir.parent().is_some_and(|p| p.ends_with("target"))
        {
            dir.pop();
            dir.pop();
        }
        Ok(dir)
    }
}

pub(crate) fn data() -> Result<PathBuf, &'static str> {
    let dir = root()?.join("data");
    fs::create_dir_all(&dir).map_err(|_| "authorization_storage_unavailable")?;
    Ok(dir)
}
