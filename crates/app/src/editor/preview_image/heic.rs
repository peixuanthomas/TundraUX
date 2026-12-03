use image::error::{DecodingError, ImageFormatHint};
use image::{DynamicImage, ImageBuffer, ImageError, Limits};
use zune_heic::HeifDecoder;
use zune_heic::zune_core::bytestream::ZCursor;
use zune_heic::zune_core::colorspace::ColorSpace;
use zune_heic::zune_core::options::DecoderOptions;

use super::{MAX_DECODE_SIDE, MAX_ENCODED_BYTES, check_decode_dimensions};

pub(super) fn decode(bytes: &[u8], mut limits: Limits) -> Result<DynamicImage, ImageError> {
    let format = ImageFormatHint::Name("HEIC".into());
    let decode_error = |error| ImageError::Decoding(DecodingError::new(format.clone(), error));
    let invalid_pixels = || ImageError::Decoding(DecodingError::from_format_hint(format.clone()));
    let options = DecoderOptions::default()
        .set_max_width(MAX_DECODE_SIDE as usize)
        .set_max_height(MAX_DECODE_SIDE as usize)
        .set_hevc_max_mdat_size(MAX_ENCODED_BYTES)
        .hvec_set_use_videotoolbox(false);
    let mut decoder = HeifDecoder::new_with_options(ZCursor::new(bytes), options);
    decoder.decode_headers().map_err(decode_error)?;
    let width = decoder.width().ok_or_else(invalid_pixels)? as u32;
    let height = decoder.height().ok_or_else(invalid_pixels)? as u32;
    check_decode_dimensions(width, height)?;
    limits.reserve(decoder.output_buffer_size().ok_or_else(invalid_pixels)? as u64)?;

    let mut pixels = decoder.decode().map_err(decode_error)?;
    if decoder.is_alpha_premultiplied() {
        let channels = decoder
            .colorspace()
            .ok_or_else(invalid_pixels)?
            .num_components();
        for pixel in pixels.chunks_exact_mut(channels) {
            let (alpha, colors) = pixel.split_last_mut().expect("image pixel has channels");
            if *alpha != 0 {
                let alpha = u16::from(*alpha);
                for color in colors {
                    *color = ((u16::from(*color) * 255 + alpha / 2) / alpha).min(255) as u8;
                }
            }
        }
    }
    match decoder.colorspace() {
        Some(ColorSpace::RGB) => {
            ImageBuffer::from_raw(width, height, pixels).map(DynamicImage::ImageRgb8)
        }
        Some(ColorSpace::RGBA) => {
            ImageBuffer::from_raw(width, height, pixels).map(DynamicImage::ImageRgba8)
        }
        Some(ColorSpace::Luma) => {
            ImageBuffer::from_raw(width, height, pixels).map(DynamicImage::ImageLuma8)
        }
        Some(ColorSpace::LumaA) => {
            ImageBuffer::from_raw(width, height, pixels).map(DynamicImage::ImageLumaA8)
        }
        _ => None,
    }
    .ok_or_else(invalid_pixels)
}
