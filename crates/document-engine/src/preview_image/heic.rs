use image::error::{DecodingError, ImageFormatHint, LimitError, LimitErrorKind};
use image::{DynamicImage, ImageBuffer, ImageError};
use zune_heic::zune_core::bytestream::{ZCursor, ZReader};
use zune_heic::zune_core::colorspace::ColorSpace;
use zune_heic::zune_core::options::DecoderOptions;
use zune_heic::{HeicErrors, HeifDecoder};
use zune_isobmff::{BoxHeader, BoxSize};

use super::{MAX_DECODE_SIDE, MAX_ENCODED_BYTES, PreviewImage};

// Nominal 48 MP phone photos can have a full sensor raster of 8064 × 6048.
const MAX_HEIC_PIXELS: u64 = 8064 * 6048;

pub(super) fn decode(bytes: &[u8], budget: usize) -> Result<DynamicImage, ImageError> {
    let options = DecoderOptions::default()
        .set_max_width(MAX_DECODE_SIDE as usize)
        .set_max_height(MAX_DECODE_SIDE as usize)
        .set_hevc_max_mdat_size(MAX_ENCODED_BYTES)
        .hvec_set_use_videotoolbox(false);
    let mut decoder = HeifDecoder::new_with_options(ZCursor::new(bytes), options);
    decoder.decode_headers().map_err(decode_error)?;
    let (width, height, color) = image_info(&decoder)?;
    if u64::from(width) * u64::from(height) > MAX_HEIC_PIXELS {
        return Err(ImageError::Limits(LimitError::from_kind(
            LimitErrorKind::DimensionError,
        )));
    }
    let side = PreviewImage::budgeted_side(budget, color.has_alpha());
    if side == 0 {
        return Err(ImageError::Limits(LimitError::from_kind(
            LimitErrorKind::InsufficientMemory,
        )));
    }
    if width.max(height) > side
        && let Some(bytes) = thumbnail_as_primary(bytes)
    {
        let mut thumbnail = HeifDecoder::new_with_options(
            ZCursor::new(bytes.as_slice()),
            options
                .set_max_width(side as usize)
                .set_max_height(side as usize),
        );
        if thumbnail.decode_headers().is_ok()
            && let Ok((w, h, thumbnail_color)) = image_info(&thumbnail)
            && w.max(h) <= side
            && (!color.has_alpha() || thumbnail_color.has_alpha())
            && (u64::from(w) * u64::from(height)).abs_diff(u64::from(h) * u64::from(width))
                <= u64::from(width.max(height))
            && let Ok(image) = decode_pixels(&mut thumbnail, w, h, thumbnail_color)
        {
            return Ok(image);
        }
    }

    let image = decode_pixels(&mut decoder, width, height, color)?;
    Ok(if width.max(height) > side {
        image.thumbnail(side, side)
    } else {
        image
    })
}

fn image_info(decoder: &HeifDecoder<ZCursor<&[u8]>>) -> Result<(u32, u32, ColorSpace), ImageError> {
    let width = decoder.width().ok_or_else(invalid_pixels)? as u32;
    let height = decoder.height().ok_or_else(invalid_pixels)? as u32;
    if width == 0 || height == 0 {
        return Err(ImageError::Limits(LimitError::from_kind(
            LimitErrorKind::DimensionError,
        )));
    }
    let color = decoder
        .colorspace()
        .filter(|color| {
            matches!(
                color,
                ColorSpace::RGB | ColorSpace::RGBA | ColorSpace::Luma | ColorSpace::LumaA
            )
        })
        .ok_or_else(invalid_pixels)?;
    Ok((width, height, color))
}

fn decode_pixels(
    decoder: &mut HeifDecoder<ZCursor<&[u8]>>,
    width: u32,
    height: u32,
    color: ColorSpace,
) -> Result<DynamicImage, ImageError> {
    let mut pixels = decoder.decode().map_err(decode_error)?;
    if decoder.is_alpha_premultiplied() {
        for pixel in pixels.chunks_exact_mut(color.num_components()) {
            let (alpha, colors) = pixel.split_last_mut().expect("image pixel has channels");
            if *alpha != 0 {
                let alpha = u16::from(*alpha);
                for color in colors {
                    *color = ((u16::from(*color) * 255 + alpha / 2) / alpha).min(255) as u8;
                }
            }
        }
    }
    match color {
        ColorSpace::RGB => {
            ImageBuffer::from_raw(width, height, pixels).map(DynamicImage::ImageRgb8)
        }
        ColorSpace::RGBA => {
            ImageBuffer::from_raw(width, height, pixels).map(DynamicImage::ImageRgba8)
        }
        ColorSpace::Luma => {
            ImageBuffer::from_raw(width, height, pixels).map(DynamicImage::ImageLuma8)
        }
        ColorSpace::LumaA => {
            ImageBuffer::from_raw(width, height, pixels).map(DynamicImage::ImageLumaA8)
        }
        _ => None,
    }
    .ok_or_else(invalid_pixels)
}

fn decode_error(error: HeicErrors) -> ImageError {
    ImageError::Decoding(DecodingError::new(
        ImageFormatHint::Name("HEIC".into()),
        error,
    ))
}

fn invalid_pixels() -> ImageError {
    ImageError::Decoding(DecodingError::from_format_hint(ImageFormatHint::Name(
        "HEIC".into(),
    )))
}

fn thumbnail_as_primary(bytes: &[u8]) -> Option<Vec<u8>> {
    let (_, meta_offset, meta) = boxes(bytes).filter(|(kind, _, _)| kind == b"meta").last()?;
    let meta = meta.get(4..)?;
    let (_, pitm_offset, pitm) = boxes(meta).find(|(kind, _, _)| kind == b"pitm")?;
    let (_, _, iref) = boxes(meta).find(|(kind, _, _)| kind == b"iref")?;
    let pitm_width = id_width(pitm)?;
    let ref_width = id_width(iref)?;
    let primary = item_id(pitm.get(4..4 + pitm_width)?);
    let thumbnail = boxes(iref.get(4..)?).find_map(|(kind, _, payload)| {
        if &kind != b"thmb" {
            return None;
        }
        let (from, targets) = payload.split_at_checked(ref_width)?;
        let count = u16::from_be_bytes(targets.get(..2)?.try_into().ok()?) as usize;
        let targets = targets.get(2..2 + count * ref_width)?;
        let id = item_id(from);
        (id != primary
            && targets
                .chunks_exact(ref_width)
                .any(|to| item_id(to) == primary))
        .then_some(id)
    })?;
    let id = thumbnail.to_be_bytes();
    let (high, low) = id.split_at(4 - pitm_width);
    if high.iter().any(|&byte| byte != 0) {
        return None;
    }
    // zune-heic only decodes the primary item. Keep every item offset intact in the copy.
    let offset = meta_offset + 4 + pitm_offset + 4;
    let mut input = bytes.to_vec();
    input
        .get_mut(offset..offset + pitm_width)?
        .copy_from_slice(low);
    Some(input)
}

fn id_width(full_box: &[u8]) -> Option<usize> {
    match *full_box.first()? {
        0 => Some(2),
        1 => Some(4),
        _ => None,
    }
}

fn item_id(bytes: &[u8]) -> u32 {
    bytes
        .iter()
        .fold(0, |id, &byte| (id << 8) | u32::from(byte))
}

fn boxes(mut bytes: &[u8]) -> impl Iterator<Item = ([u8; 4], usize, &[u8])> {
    let mut offset = 0;
    std::iter::from_fn(move || {
        let header = BoxHeader::read(&mut ZReader::new(ZCursor::new(bytes))).ok()?;
        let start = header.get_header_size() as usize;
        let end = match *header.get_total_size() {
            BoxSize::Absolute(size) => usize::try_from(size).ok()?,
            BoxSize::ToEnd => bytes.len(),
        };
        let payload = bytes.get(start..end)?;
        let next = (header.get_box_type().0, offset + start, payload);
        bytes = &bytes[end..];
        offset += end;
        Some(next)
    })
}
