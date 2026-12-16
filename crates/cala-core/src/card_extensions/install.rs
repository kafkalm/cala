//! Inspect the exact package that will be installed. Never execute a manifest to preview it.
use super::*;
use anyhow::Context;
use std::{
    fs,
    io::{Cursor, Read, Seek},
    path::{Path, PathBuf},
    time::Duration,
};
use tempfile::TempDir;

#[derive(Deserialize)]
#[serde(rename_all = "lowercase", tag = "kind", content = "value")]
pub(crate) enum Source {
    Github(String),
    Zip(PathBuf),
    Directory(PathBuf),
}

enum Package {
    Archive(TempDir),
    Directory(PathBuf),
}
impl Package {
    fn path(&self) -> &Path {
        match self {
            Self::Archive(tmp) => tmp.path(),
            Self::Directory(path) => path,
        }
    }
    fn unpack(data: &Path, reader: impl Read + Seek) -> Result<Self> {
        let mut archive = zip::ZipArchive::new(reader).context("Invalid ZIP file")?;
        ensure!(
            archive
                .decompressed_size()
                .is_some_and(|size| size <= 256 * 1024 * 1024),
            "Extension exceeds 256 MiB"
        );
        for index in 0..archive.len() {
            let file = archive.by_index_raw(index)?;
            ensure!(
                file.enclosed_name().is_some() && !file.is_symlink(),
                "Invalid file in extension ZIP"
            );
        }
        let tmp = tempfile::tempdir_in(data)?;
        archive.extract_unwrapped_root_dir(tmp.path(), zip::read::root_dir_common_filter)?;
        Ok(Self::Archive(tmp))
    }
    fn publish(&self, dest: &Path) -> Result<()> {
        ensure!(
            dest.symlink_metadata().is_err(),
            "Extension already installed"
        );
        match self {
            Self::Archive(tmp) => fs::rename(tmp.path(), dest)?,
            Self::Directory(src) => {
                #[cfg(unix)]
                std::os::unix::fs::symlink(src, dest)?;
                #[cfg(windows)]
                std::os::windows::fs::symlink_dir(src, dest)?;
            }
        }
        Ok(())
    }
}
struct Pending {
    package: Package,
    manifest: Manifest,
}

#[derive(Default)]
pub(crate) struct Installer(Arc<Mutex<HashMap<String, Pending>>>);
impl Installer {
    pub async fn inspect(&self, data: &Path, source: Source) -> Result<Value> {
        let data = data.to_owned();
        let archive = match &source {
            Source::Github(input) => Some(github("https://api.github.com", input).await?),
            _ => None,
        };
        let (package, manifest) = tokio::task::spawn_blocking(move || -> Result<_> {
            let package = match source {
                Source::Directory(path) => Package::Directory(path.canonicalize()?),
                Source::Zip(path) => Package::unpack(&data, fs::File::open(path)?)?,
                Source::Github(_) => Package::unpack(&data, Cursor::new(archive.unwrap()))?,
            };
            let manifest = Manifest::from_dir(package.path())?;
            ensure!(
                data.join("card-extensions")
                    .join(&manifest.id)
                    .symlink_metadata()
                    .is_err(),
                "Extension already installed"
            );
            Ok((package, manifest))
        })
        .await??;
        let ticket = uuid::Uuid::new_v4().to_string();
        let mut info = manifest.describe();
        info["ticket"] = json!(ticket);
        self.0
            .lock()
            .unwrap()
            .insert(ticket.clone(), Pending { package, manifest });
        // Release unconfirmed downloads even if the client disappears.
        let pending = Arc::downgrade(&self.0);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(900)).await;
            if let Some(pending) = pending.upgrade() {
                let expired = pending.lock().unwrap().remove(&ticket);
                drop(expired);
            }
        });
        Ok(info)
    }
    pub fn install(&self, data: &Path, ticket: &str, conn: &rusqlite::Connection) -> Result<Value> {
        let mut pending = self.0.lock().unwrap();
        let p = pending.get(ticket).context("Preview expired")?;
        ensure!(
            Manifest::from_dir(p.package.path())? == p.manifest,
            "Extension changed since preview"
        );
        let root = data.join("card-extensions");
        fs::create_dir_all(&root)?;
        // Removing a folder manually can leave enabled project preferences behind.
        // Never activate a new package just because it reuses an old ID.
        let tx = conn.unchecked_transaction()?;
        let prefs = settings(&tx)?;
        let projects = prefs
            .projects
            .into_iter()
            .map(|(id, rows)| (Some(id), rows));
        for (project, mut entries) in projects.chain([(None, prefs.global)]) {
            if let Some(setting) = entries
                .iter_mut()
                .find(|e| e.id == p.manifest.id && e.enabled)
            {
                setting.enabled = false;
                write_settings(&tx, project.as_deref(), &entries)?;
            }
        }
        p.package.publish(&root.join(&p.manifest.id))?;
        tx.commit()?;
        let info = p.manifest.describe();
        pending.remove(ticket);
        Ok(info)
    }
}

fn asset(release: &Value) -> Result<&str> {
    let assets = release["assets"]
        .as_array()
        .context("Missing release assets")?;
    let target = format!(
        "cala-extension-{}-{}.zip",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let zips: Vec<_> = assets
        .iter()
        .filter(|a| a["name"].as_str().is_some_and(|s| s.ends_with(".zip")))
        .collect();
    if zips.is_empty() {
        return release["zipball_url"]
            .as_str()
            .context("Missing source archive");
    }
    let mut generic = zips.iter().filter(|a| {
        let name = a["name"].as_str().unwrap();
        !name.starts_with("cala-extension-")
            && !name.split(['-', '_', '.']).any(|part| {
                matches!(
                    part.to_ascii_lowercase().as_str(),
                    "linux"
                        | "macos"
                        | "darwin"
                        | "windows"
                        | "win32"
                        | "win64"
                        | "freebsd"
                        | "x86"
                        | "x64"
                        | "amd64"
                        | "aarch64"
                        | "arm64"
                )
            })
    });
    zips.iter()
        .find(|a| a["name"] == target)
        .or_else(|| zips.iter().find(|a| a["name"] == "cala-extension.zip"))
        .or_else(|| {
            let first = generic.next()?;
            generic.next().is_none().then_some(first)
        })
        .and_then(|a| a["browser_download_url"].as_str())
        .context("No compatible ZIP in GitHub release")
}

async fn github(api: &str, input: &str) -> Result<Vec<u8>> {
    let repo = crate::radar::github::repository(input.trim().trim_end_matches(".git"))
        .context("Expected owner/repository")?;
    let client = reqwest::Client::builder()
        .user_agent("Cala")
        .timeout(Duration::from_secs(45))
        .build()?;
    let root = format!("{api}/repos/{repo}");
    let release = client.get(format!("{root}/releases/latest")).send().await?;
    let download = if release.status() == reqwest::StatusCode::NOT_FOUND {
        format!("{root}/zipball")
    } else {
        asset(&release.error_for_status()?.json().await?)?.to_owned()
    };
    let mut response = client.get(download).send().await?.error_for_status()?;
    let mut bytes = vec![];
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len() + chunk.len() <= 128 * 1024 * 1024,
            "Download exceeds 128 MiB"
        );
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{routing::get, Json, Router};
    use std::io::Write;

    fn zip_bytes(name: &str) -> Vec<u8> {
        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        archive
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        archive.write_all(br#"{"api_version":1,"name":"Budget","id":"test.budget","input":"topic","command":["node","app.js"],"preview":[{"label":"Tokens","text":"50%"}]}"#).unwrap();
        archive.finish().unwrap().into_inner()
    }

    #[tokio::test]
    async fn github_resolves_release_asset_and_default_branch() -> Result<()> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let api = format!("http://{}", listener.local_addr()?);
        let url = format!("{api}/download");
        let app=Router::new()
            .route("/repos/studio/one/releases/latest",get(move ||async move {
                Json(json!({"assets":[{"name":"cala-extension.zip","browser_download_url":url}]}))
            }))
            .route("/download",get(|| async{zip_bytes("extension.json")}))
            .route("/repos/studio/two/zipball",get(||async{zip_bytes("studio-two-abc/extension.json")}));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let tmp = tempfile::tempdir()?;
        for input in ["studio/one", "https://github.com/studio/two.git"] {
            let bytes = github(&api, input).await?;
            let pkg = Package::unpack(tmp.path(), Cursor::new(bytes))?;
            let manifest = Manifest::from_dir(pkg.path())?;
            assert_eq!(manifest.describe()["preview"][0]["text"], "50%");
        }
        server.abort();
        Ok(())
    }

    #[tokio::test]
    async fn confirm_uses_inspected_zip_once_and_never_overwrites() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("plugin.zip");
        fs::write(&path, zip_bytes("extension.json"))?;
        let installer = Installer::default();
        let info = installer
            .inspect(root.path(), Source::Zip(path.clone()))
            .await?;
        let ticket = info["ticket"].as_str().unwrap();
        assert_eq!(info["enabled"], false);
        assert!(!root.path().join("card-extensions").exists());
        fs::remove_file(&path)?;
        let conn = rusqlite::Connection::open_in_memory()?;
        conn.execute_batch("CREATE TABLE card_extension_defaults(singleton INTEGER PRIMARY KEY, entries TEXT); CREATE TABLE card_extension_settings(project TEXT PRIMARY KEY,entries TEXT)")?;
        conn.execute(
            "INSERT INTO card_extension_settings VALUES('project',?)",
            [r#"[{"id":"test.budget","enabled":true}]"#],
        )?;
        conn.execute(
            "INSERT INTO card_extension_defaults SELECT 1,entries FROM card_extension_settings",
            [],
        )?;
        installer.install(root.path(), ticket, &conn)?;
        let prefs = settings(&conn)?;
        assert!(!prefs.projects["project"][0].enabled);
        assert!(!prefs.global[0].enabled);
        assert!(installer.install(root.path(), ticket, &conn).is_err());
        assert!(Manifest::read(root.path(), "test.budget").is_ok());
        fs::write(&path, zip_bytes("extension.json"))?;
        assert!(installer
            .inspect(root.path(), Source::Zip(path))
            .await
            .is_err());
        Ok(())
    }

    #[test]
    fn choose_compatible_release_and_reject_escaping_paths() {
        let target = format!(
            "cala-extension-{}-{}.zip",
            std::env::consts::OS,
            std::env::consts::ARCH
        );
        assert_eq!(asset(&json!({"assets":[{"name":"cala-extension.zip","browser_download_url":"all"},{"name":target,"browser_download_url":"native"}]})).unwrap(),"native");
        assert!(asset(&json!({"assets":[{"name":"cala-extension-foreign-arch.zip","browser_download_url":"wrong"}]})).is_err());
        let other = json!({"name":"plugin-windows-x86_64.zip","browser_download_url":"wrong"});
        assert!(asset(&json!({"assets":[other]})).is_err());
        let generic = json!({"name":"plugin.zip","browser_download_url":"portable"});
        assert_eq!(
            asset(&json!({"assets":[other,generic]})).unwrap(),
            "portable"
        );
        assert!(asset(&json!({"assets":[generic, generic]})).is_err());
        let tmp = tempfile::tempdir().unwrap();
        assert!(Package::unpack(tmp.path(), Cursor::new(zip_bytes("../extension.json"))).is_err());
    }
}
