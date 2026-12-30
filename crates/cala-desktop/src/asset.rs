//! Only use paths returned by this machine's Core. A peer's paths belong
//! to that executor, so read bounded ranges through the same task route.
use super::*;
use std::{
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

pub(crate) struct Asset {
    pub size: u64,
    pub mime: String,
    origin: Origin,
}

enum Origin {
    Local(PathBuf),
    Peer(Core, String),
}

pub(crate) enum File {
    Local(PathBuf),
    Cached(NamedTempFile),
}
impl File {
    pub fn path(&self) -> &Path {
        match self {
            Self::Local(p) => p,
            Self::Cached(f) => f.path(),
        }
    }
}

impl Asset {
    pub fn local(path: &str) -> anyhow::Result<Self> {
        Ok(Self {
            size: fs::metadata(path)?.len(),
            mime: String::new(),
            origin: Origin::Local(path.into()),
        })
    }
    pub fn fetch(core: &Core, task: &str, path: &str, event: Option<i64>) -> anyhow::Result<Self> {
        let route = rich::file_route(task, path, event);
        #[derive(serde::Deserialize)]
        struct Info {
            path: PathBuf,
            size: u64,
            mime: String,
        }
        let (_, bytes) = core.content(&format!("{route}&stat=true"))?;
        let Info { path, size, mime } = serde_json::from_slice(&bytes)?;
        let origin = if core.is_local() && owner(task).is_empty() {
            Origin::Local(path)
        } else {
            Origin::Peer(core.clone(), route)
        };
        Ok(Self { size, mime, origin })
    }
    pub fn local_path(&self) -> Option<&Path> {
        match &self.origin {
            Origin::Local(p) => Some(p),
            _ => None,
        }
    }
    fn copy(&self, mut offset: u64, mut length: u64, mut out: impl Write) -> anyhow::Result<()> {
        match &self.origin {
            Origin::Local(path) => {
                let mut f = fs::File::open(path)?;
                f.seek(SeekFrom::Start(offset))?;
                anyhow::ensure!(
                    std::io::copy(&mut f.take(length), &mut out)? == length,
                    "File changed while reading"
                );
            }
            Origin::Peer(core, route) => {
                while length > 0 {
                    let n = length.min(1024 * 1024);
                    let (_, part) = core.content(&format!("{route}&offset={offset}&length={n}"))?;
                    anyhow::ensure!(part.len() as u64 == n, "File changed while reading");
                    out.write_all(&part)?;
                    offset += n;
                    length -= n;
                }
            }
        }
        Ok(())
    }
    pub fn bytes(&self, start: u64, len: u64) -> anyhow::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.copy(start, len.min(self.size.saturating_sub(start)), &mut bytes)?;
        Ok(bytes)
    }
    pub fn file(self) -> anyhow::Result<File> {
        if let Origin::Local(path) = self.origin {
            return Ok(File::Local(path));
        }
        let mut f = NamedTempFile::new()?;
        self.copy(0, self.size, &mut f)?;
        Ok(File::Cached(f))
    }
}
