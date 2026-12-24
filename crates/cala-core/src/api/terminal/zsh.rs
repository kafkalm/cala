use portable_pty::CommandBuilder;
use std::fs;
use tempfile::TempDir;

// Embed the main highlighter from https://github.com/zsh-users/zsh-syntax-highlighting
// v0.8.0. The executor may have no network access or local plugin installation.
pub(super) fn prepare(cmd: &mut CommandBuilder) -> std::io::Result<TempDir> {
    let dir = tempfile::Builder::new().prefix("cala-zsh-").tempdir()?;
    let root = dir.path();
    fs::create_dir_all(root.join("highlighters/main"))?;
    fs::write(root.join(".zshenv"), include_str!("startup.zsh"))?;
    fs::write(root.join("completion.zsh"), include_str!("completion.zsh"))?;
    macro_rules! install {
        ($file:literal) => {
            fs::write(
                root.join($file),
                include_bytes!(concat!("../../../vendor/zsh-syntax-highlighting/", $file)),
            )?;
        };
    }
    install!(".version");
    install!(".revision-hash");
    install!("COPYING.md");
    install!("zsh-syntax-highlighting.zsh");
    install!("highlighters/main/main-highlighter.zsh");
    if let Some(original) = cmd.get_env("ZDOTDIR").map(ToOwned::to_owned) {
        cmd.env("CALA_ORIGINAL_ZDOTDIR", original);
    }
    cmd.env("ZDOTDIR", root);
    Ok(dir)
}
