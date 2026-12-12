use std::borrow::Cow;
use std::fmt::Write as _;
use std::io::Write as _;

use flate2::{Compression, write::ZlibEncoder};
use image::DynamicImage;
use ratatui::{
    buffer::Buffer,
    layout::{Rect, Size},
    widgets::Widget,
};
use ratatui_image::{
    Image,
    picker::cap_parser::Parser,
    protocol::{Protocol, kitty::Kitty},
    sliced::SlicedProtocol,
};

use super::{ImageKey, PreparedProtocol};

pub(super) fn encode(
    rgba: &[u8],
    pixels: [u32; 2],
    key: &ImageKey,
    id: u32,
) -> Option<(PreparedProtocol, String)> {
    let mut payload = Cow::Borrowed(rgba);
    let mut compression = "";
    let mut format = 32;
    const SAMPLE: usize = 32 * 1024;
    if rgba.len() >= 2 * SAMPLE {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        // Reuse the probe as the start of the stream. Noisy photos can skip a
        // full deflate pass whose result would be larger than raw RGB.
        encoder.write_all(&rgba[..SAMPLE]).ok()?;
        encoder.flush().ok()?;
        if encoder.total_out() <= (SAMPLE / 4 * 3) as u64 {
            encoder.write_all(&rgba[SAMPLE..]).ok()?;
            let compressed = encoder.finish().ok()?;
            if compressed.len() <= rgba.len() / 4 * 3 {
                payload = Cow::Owned(compressed);
                compression = "o=z,";
            }
        }
        if compression.is_empty() && rgba.chunks_exact(4).all(|pixel| pixel[3] == 255) {
            let mut rgb = vec![0; rgba.len() / 4 * 3];
            for (dst, src) in rgb.chunks_exact_mut(3).zip(rgba.chunks_exact(4)) {
                dst.copy_from_slice(&src[..3]);
            }
            payload = Cow::Owned(rgb);
            format = 24;
        }
    }

    let [width, height] = pixels;
    let Size {
        width: cols,
        height: rows,
    } = key.size;
    let (action, protocol) = if key.single_preview.is_some() {
        // Keep the cursor at the anchor, then advance one cell as expected by Crossterm.
        let place = format!("\x1b_Gq=2,a=p,i={id},p=1,c={cols},r={rows},C=1\x1b\\ ");
        ("a=t", PreparedProtocol::KittyPreview(place))
    } else {
        let kitty = Kitty::new(DynamicImage::new_rgba8(1, 1), key.size, id, key.tmux).ok()?;
        // Keep ratatui-image's placement rendering but discard its one-shot dummy upload.
        let scratch = Rect::new(0, 0, 1, 1);
        Image::new(&Protocol::Kitty(kitty.clone()))
            .allow_clipping(true)
            .render(scratch, &mut Buffer::empty(scratch));
        let protocol = if key.scrolling {
            PreparedProtocol::KittyRows(SlicedProtocol::Kitty(kitty))
        } else {
            PreparedProtocol::Fixed(Protocol::Kitty(kitty))
        };
        ("a=T,U=1", protocol)
    };
    let (start, escape, end) = Parser::tmux_start_escape_end(key.tmux);
    let chunks = payload.chunks(3072);
    // Include control strings so the final packet doesn't double a multi-megabyte allocation.
    let mut upload = String::with_capacity(payload.len().div_ceil(3) * 4 + chunks.len() * 32 + 128);
    let last = chunks.len() - 1;
    for (index, chunk) in chunks.enumerate() {
        let _ = write!(upload, "{start}{escape}_Gq=2,");
        if index == 0 {
            let _ = write!(
                upload,
                "i={id},{action},f={format},t=d,s={width},v={height},c={cols},r={rows},{compression}"
            );
        }
        let _ = write!(upload, "m={};", u8::from(index != last));
        base64_simd::STANDARD.encode_append(chunk, &mut upload);
        let _ = write!(upload, "{escape}\\{end}");
    }
    Some((protocol, upload))
}
