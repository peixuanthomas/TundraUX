use super::{Reply, Session};
use crate::{Frame, Item, Kind};
use base64_simd::STANDARD;
use image::{ImageReader, Limits};
use serde_json::json;
use std::{collections::HashSet, io};

const MAX_IMAGES: usize = 32;
const PIXEL_BUDGET: usize = 32 * 1024 * 1024;

impl Session<'_> {
    pub(super) fn reading_images(&mut self, items: &[Item]) -> io::Result<()> {
        let mut sources = HashSet::new();
        let mut missing = Vec::new();
        for item in items {
            if item.kind != Kind::Image || item.url.is_empty() || !sources.insert(&item.url) {
                continue;
            }
            if !self.view.page.images.contains_key(&item.url) {
                missing.push(&item.url);
            }
            if sources.len() == MAX_IMAGES {
                break;
            }
        }
        self.view.page.images.retain(|url, _| sources.contains(url));
        let frame = self.tab(self.active).unwrap().frame.clone();
        for url in missing {
            if let Some((prefix, content)) = url.split_once(',')
                && prefix.starts_with("data:image/")
                && prefix.ends_with(";base64")
            {
                self.read_image(url.clone(), content);
            } else if url.starts_with("https://") || url.starts_with("http://") {
                // Ask Chromium for the current document's resource, without a separate HTTP request.
                self.request(
                    self.active,
                    "Page.getResourceContent",
                    json!({"frameId": frame, "url": url}),
                    Reply::Image(url.clone()),
                )?;
            }
        }
        Ok(())
    }

    pub(super) fn read_image(&mut self, url: String, content: &str) -> Option<()> {
        let used: usize = self
            .view
            .page
            .images
            .values()
            .map(|image| image.rgba.len())
            .sum();
        let side = ((PIXEL_BUDGET - used) / 4).isqrt().min(1536) as u32;
        if side == 0 {
            return None;
        }
        let bytes = STANDARD.decode_to_vec(content.as_bytes()).ok()?;
        let mut reader = ImageReader::new(io::Cursor::new(bytes))
            .with_guessed_format()
            .ok()?;
        let mut limits = Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(64 * 1024 * 1024);
        reader.limits(limits);
        let mut image = reader.decode().ok()?;
        if image.width().max(image.height()) > side {
            image = image.thumbnail(side, side);
        }
        let pic = Frame {
            id: self.next(),
            tab: self.active,
            width: image.width(),
            height: image.height(),
            rgba: image.into_rgba8().into_raw().into(),
            jpeg: None,
        };
        self.view.page.images.insert(url, pic);
        Some(())
    }
}
