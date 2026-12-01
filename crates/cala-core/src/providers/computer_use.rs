use std::env;
use std::path::PathBuf;

pub(super) fn driver() -> Option<PathBuf> {
    let binary = if cfg!(windows) {
        "cua-driver.exe"
    } else {
        "cua-driver"
    };
    let candidates = match env::var_os("CALA_CUA_DRIVER_BIN") {
        Some(path) => vec![PathBuf::from(path)],
        None => {
            let mut paths = Vec::new();
            if let Some(home) = env::var_os("HOME") {
                paths.push(PathBuf::from(home).join(".local/bin").join(binary));
            }
            paths.extend(
                env::split_paths(&env::var_os("PATH").unwrap_or_default())
                    .map(|dir| dir.join(binary)),
            );
            paths
        }
    };
    candidates.into_iter().find(|path| {
        if !path.is_absolute() {
            return false;
        }
        path.metadata().is_ok_and(|m| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                m.is_file() && m.permissions().mode() & 0o111 != 0
            }
            #[cfg(not(unix))]
            {
                m.is_file()
            }
        })
    })
}
