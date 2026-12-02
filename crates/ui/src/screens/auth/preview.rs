use std::sync::Arc;

use image::{Pixel, Rgba, RgbaImage, imageops::FilterType};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::RuntimeAsciiAssets;

const ICON_PIXELS: u16 = 8;
pub(super) const SAMPLE_APP_IDS: [&str; 2] = ["builtin.explorer", "builtin.settings"];

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SetupIconPreviews(pub(super) Arc<[SetupIconPreview; 2]>);

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct SetupIconPreview {
    pub text: Vec<String>,
    image: Option<RgbaImage>,
}

impl SetupIconPreviews {
    pub fn prepare(assets: &RuntimeAsciiAssets, include_images: bool) -> Self {
        Self(Arc::new(SAMPLE_APP_IDS.map(|id| {
            SetupIconPreview {
                text: assets
                    .app_icon(id)
                    .map_or_else(Vec::new, |icon| icon.lines().to_vec()),
                image: if include_images && assets.theme_id() == crate::DEFAULT_THEME_ID {
                    assets
                        .app_icon_image_bytes(id)
                        .and_then(|bytes| image::load_from_memory(bytes).ok())
                        .map(|image| {
                            image
                                .resize_exact(
                                    u32::from(ICON_PIXELS),
                                    u32::from(ICON_PIXELS),
                                    FilterType::Triangle,
                                )
                                .into_rgba8()
                        })
                } else {
                    None
                },
            }
        })))
    }
}

impl SetupIconPreview {
    pub(super) fn render_image(
        &self,
        frame: &mut Frame<'_>,
        area: Rect,
        background: Color,
    ) -> bool {
        let Some(image) = &self.image else {
            return false;
        };
        let height = ICON_PIXELS / 2;
        if area.width < ICON_PIXELS || area.height < height {
            return false;
        }
        let x = area.x + (area.width - ICON_PIXELS) / 2;
        let y = area.y + (area.height - height) / 2;
        let (r, g, b) = crate::theme::color_rgb(background).unwrap_or_default();
        let blend = |pixel: &Rgba<u8>| {
            let mut color = Rgba([r, g, b, 255]);
            color.blend(pixel);
            Color::Rgb(color[0], color[1], color[2])
        };
        for row in 0..height {
            for column in 0..ICON_PIXELS {
                let pixel_x = u32::from(column);
                let pixel_y = u32::from(row) * 2;
                let upper = image.get_pixel(pixel_x, pixel_y);
                let lower = image.get_pixel(pixel_x, pixel_y + 1);
                if upper[3] != 0 || lower[3] != 0 {
                    frame.buffer_mut()[(x + column, y + row)]
                        .set_symbol("▀")
                        .set_fg(blend(upper))
                        .set_bg(blend(lower));
                }
            }
        }
        true
    }
}
