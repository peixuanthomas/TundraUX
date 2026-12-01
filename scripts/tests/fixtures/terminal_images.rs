use std::sync::Arc;

use ratatui::layout::Rect;
use workspace_protocol::Image;

pub const SAMPLES: usize = 40;
pub const VIEWPORT: Rect = Rect::new(0, 0, 146, 46);
pub const CELL_SIZE: [u16; 2] = [8, 16];
const PIXELS: u32 = 64;

fn pixels(seed: u32) -> Arc<[u8]> {
    (0..PIXELS * PIXELS)
        .flat_map(|index| {
            let (x, y) = (index % PIXELS, index / PIXELS);
            [
                (x * 3 + y + seed * 17) as u8,
                (x / 8 * 31 + y * 2 + seed * 29) as u8,
                (y / 8 * 37 + x + seed * 43) as u8,
                255,
            ]
        })
        .collect::<Vec<_>>()
        .into()
}

pub fn images(count: u16, repeated: bool) -> Vec<Image> {
    let shared = pixels(0);
    (0..count)
        .map(|index| {
            let area = workspace_protocol::Rect {
                x: 2 + index % 16 * 9,
                y: 2 + index / 16 * 5,
                width: 8,
                height: 4,
            };
            Image {
                image_id: u64::from(if repeated { 1 } else { index + 1 }),
                preview_id: None,
                rows: None,
                width: PIXELS,
                height: PIXELS,
                rgba: if repeated {
                    shared.clone()
                } else {
                    pixels(u32::from(index))
                },
                source: [0, 0, PIXELS, PIXELS],
                padding: [0; 4],
                cell_size: CELL_SIZE,
                area,
                visible: vec![area],
                z_index: 0,
            }
        })
        .collect()
}
