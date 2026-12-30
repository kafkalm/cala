//! Local selections are shared by creation, chat and race composers. Only paths
//! go into drafts. Recalled queue attachments already exist on the target Core.
use crate::{
    Core, routed,
    ui::{label, row, ty},
};
use gpui::{Div, Hsla, prelude::*, px};
use serde_json::{Value, json};
use std::{collections::HashSet, fs, path::PathBuf};
use unicode_segmentation::UnicodeSegmentation;

pub(crate) const MAX_FILES: usize = 8;
const MAX_BYTES: u64 = 8 * 1024 * 1024;

fn fits(files: &[PathBuf], uploaded: usize) -> bool {
    files.len() + uploaded <= MAX_FILES
        && !files
            .iter()
            .any(|p| p.metadata().is_ok_and(|v| v.len() > MAX_BYTES))
}

#[derive(Default)]
pub(crate) struct Selection {
    paths: Vec<PathBuf>,
    missing: HashSet<PathBuf>,
}

impl Selection {
    pub(crate) fn restore(paths: Vec<PathBuf>, uploaded: bool) -> Self {
        // A pending creation can use the saved upload even if its local file moved.
        let missing = paths
            .iter()
            .filter(|p| !uploaded && !p.is_file())
            .cloned()
            .collect();
        Self { paths, missing }
    }

    pub(crate) fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    pub(crate) fn missing(&self) -> &HashSet<PathBuf> {
        &self.missing
    }

    pub(crate) fn can_add(&self, uploaded: usize) -> bool {
        self.paths.len() + uploaded < MAX_FILES || !self.missing.is_empty()
    }

    pub(crate) fn remove(&mut self, index: usize) {
        let path = self.paths.remove(index);
        if !self.paths.contains(&path) {
            self.missing.remove(&path);
        }
    }

    pub(crate) fn clear_sent(&mut self, sent: &[PathBuf]) {
        if self.paths.starts_with(sent) {
            self.paths.drain(..sent.len());
            self.missing.retain(|p| self.paths.contains(p));
        }
    }

    /// Validate the entire batch before changing the visible selection.
    pub(crate) fn try_add(
        &mut self,
        paths: Vec<PathBuf>,
        replace: Option<usize>,
        uploaded: usize,
    ) -> bool {
        let mut next = self.paths.clone();
        let mut replacement = replace;
        for path in paths {
            let index = replacement.take().or_else(|| {
                next.iter().position(|p| {
                    p.file_name() == path.file_name() && (self.missing.contains(p) || !p.is_file())
                })
            });
            if let Some(i) = index {
                next[i] = path
            } else {
                next.push(path)
            }
        }
        if !fits(&next, uploaded) {
            return false;
        }
        *self = Self::restore(next, false);
        true
    }
}

pub(crate) fn upload(core: &Core, host: &str, files: &[PathBuf]) -> anyhow::Result<Vec<Value>> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    // The selected file can grow before the background task reads it.
    anyhow::ensure!(fits(files, 0), "最多 8 个附件，每个不超过 8 MiB");
    let mut uploaded = vec![];
    for f in files {
        let name = f.file_name().unwrap_or_default().to_string_lossy();
        // Keep the desktop FileReader error in the compose area when an
        // item is moved after selection. Avoid exposing the local path.
        let bytes = match fs::read(f) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                anyhow::bail!(
                    "A requested file or directory could not be found at the time an operation was processed."
                )
            }
            other => other?,
        };
        let data = STANDARD.encode(bytes);
        uploaded.push(core.request(
            "POST",
            &routed(host, "attachments"),
            json!({"data":data,"name":name}),
        )?);
    }
    Ok(uploaded)
}

fn split_name<'a>(name: &'a str, files: &[PathBuf]) -> (&'a str, &'a str) {
    let siblings = || {
        files
            .iter()
            .filter_map(|p| p.file_name()?.to_str())
            .filter(|n| *n != name)
    };
    let mut previous = 0;
    for (index, cluster) in name.grapheme_indices(true) {
        if !siblings().any(|n| n.starts_with(&name[..index + cluster.len()])) {
            // Intl.Segmenter in AttachmentName returns UTF-16 offsets.
            if name[..index].encode_utf16().count() >= 6 {
                return name.split_at(previous);
            }
            break;
        }
        previous = index;
    }
    ("", name)
}

pub(crate) fn name(name: &str, files: &[PathBuf], color: Hsla) -> Div {
    let (prefix, tail) = split_name(name, files);
    row()
        .overflow_hidden()
        .when(!prefix.is_empty(), |v| {
            v.child(
                label(prefix.to_string(), ty::META, color)
                    .min_w(px(22.))
                    .flex_1()
                    .truncate(),
            )
        })
        .child(
            label(tail.to_string(), ty::META, color)
                .min_w_0()
                .truncate(),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keep_distinguishing_suffixes_on_cluster_boundaries() {
        let one = "项目设计稿👩‍💻01.png";
        let files = [one.into(), "项目设计稿👩‍💻02.png".into()];
        assert_eq!(split_name(one, &files), ("项目设计稿👩‍💻", "01.png"));
        assert_eq!(split_name(one, &[]), ("", one));
        let pages = ["订单预览.html".into(), "订单.csv".into()];
        assert_eq!(split_name("订单.csv", &pages), ("", "订单.csv"));
    }

    #[test]
    fn capacity_includes_recalled_uploads_and_rejection_keeps_the_draft() {
        let file = PathBuf::from(env!("CARGO_MANIFEST_PATH"));
        let mut files = Selection::default();
        assert!(files.try_add(vec![file.clone()], None, MAX_FILES - 1));
        assert!(!files.try_add(vec![file.clone()], None, MAX_FILES - 1));
        assert_eq!(files.paths(), [file]);
    }

    #[test]
    fn recover_missing_file_in_place_and_keep_files_staged_during_send() {
        let toml = PathBuf::from(env!("CARGO_MANIFEST_PATH"));
        let moved = toml.join("moved/Cargo.toml");
        assert!(
            Selection::restore(vec![moved.clone()], true)
                .missing()
                .is_empty()
        );
        let mut files = Selection::restore(vec![moved.clone()], false);
        assert!(files.missing().contains(&moved));
        let lock = toml.with_file_name("Cargo.lock");
        assert!(files.try_add(vec![toml.clone(), lock.clone()], None, 0));
        assert!(files.missing().is_empty());
        files.clear_sent(&[moved]);
        assert_eq!(files.paths().len(), 2);
        files.clear_sent(&[toml]);
        assert_eq!(files.paths(), [lock]);
    }
}
