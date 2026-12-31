//! The window owns visible rows. Keep a small recent set for virtual rows
//! temporarily pushed out of the viewport while text or images are measured.
use super::*;
use std::{cell::RefCell, collections::VecDeque};

const MAX_ITEMS: usize = 16;
const MAX_BYTES: usize = 32 * 1024 * 1024;

#[derive(Default)]
pub(crate) struct MediaCache(RefCell<VecDeque<(String, Entity<Media>)>>);

impl MediaCache {
    pub(super) fn image(
        &self,
        key: String,
        w: &mut Window,
        cx: &mut App,
        init: impl FnOnce(&mut Window, &mut Context<Media>) -> Media,
    ) -> Entity<Media> {
        // Keep the visible handle even for an image larger than the cache.
        let slot = w.use_keyed_state(key.clone(), cx, |w, cx| {
            let mut recent = self.0.borrow_mut();
            let image = if let Some(i) = recent.iter().position(|(id, _)| *id == key) {
                recent.remove(i).unwrap().1
            } else {
                cx.new(|cx| init(w, cx))
            };
            cx.observe(&image, |_, _, cx| cx.notify()).detach();
            recent.push_front((key, image.clone()));
            recent.truncate(MAX_ITEMS);
            image
        });
        slot.read(cx).clone()
    }

    pub(super) fn trim(&self, cx: &App) {
        let mut budget = MAX_BYTES;
        self.0.borrow_mut().retain(|(_, media)| {
            let media = media.read(cx);
            let Some(photo) = &media.image else {
                // Share in-flight work, but retry failures on a later mount.
                return media.error.is_none();
            };
            let photo = photo.read(cx);
            let source = match &media.source {
                Embed::Image(uri, _) => uri.len(),
                Embed::Diagram { code, .. } => code.len(),
                _ => 0,
            };
            let bytes = source + photo.retained_bytes();
            if bytes > budget {
                return false;
            }
            budget -= bytes;
            true
        });
    }
}

impl Photo {
    fn retained_bytes(&self) -> usize {
        let encoded = match &self.source {
            PhotoSource::Memory(image) => image.bytes().len(),
            // File-backed previews only keep the decoded thumbnail in memory.
            PhotoSource::File(..) => 0,
        };
        encoded
            + (0..self.frame.frame_count())
                .map(|i| self.frame.as_bytes(i).map_or(0, <[u8]>::len))
                .sum::<usize>()
    }
}
