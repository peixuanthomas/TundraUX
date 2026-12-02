use animate::Interpolate;
use ratatui::{
    buffer::{Buffer, CellDiffOption, CellWidth},
    layout::Rect,
    style::{Color, Modifier},
};

use super::{HomeViewModel, home_layout, render::HOME_TILE_GAP};
use crate::{ColorCapability, RenderContext};

/// Light the padding around Home icons without changing labels or image cells.
pub fn render_home_aurora(
    buffer: &mut Buffer,
    main: Rect,
    home: &HomeViewModel,
    context: &RenderContext,
    progress: u16,
) {
    if progress == 0 || progress >= 1_000 || context.motion.reduced_motion {
        return;
    }
    let layout = home_layout(main, home);
    let Some(first) = layout.items.first() else {
        return;
    };
    let bottom = layout.items.last().unwrap().area.bottom();
    let mut grid = layout.content;
    grid.height = grid
        .height
        .min(bottom.saturating_sub(grid.y).saturating_add(HOME_TILE_GAP));
    if let Some(scrollbar) = layout.scrollbar {
        grid.width = scrollbar.x.saturating_sub(grid.x);
    }
    let selected = layout
        .items
        .iter()
        .find(|item| item.index == home.selected_entry_index())
        .map(|item| item.area);
    let tile_height = first.area.height;
    let phase = f32::from(progress) / 1_000.0;
    let radius = (f32::from(grid.width) * 0.16).clamp(5.0, 20.0);
    let sweep = (phase / 0.75).min(1.0);
    let head = f32::from(grid.x) - radius + sweep * (f32::from(grid.width) + 2.0 * radius);
    let finish = ((phase - 0.65) / 0.35).clamp(0.0, 1.0);
    let pulse = (std::f32::consts::PI * finish).sin();
    let rgb = |color| crate::theme::color_rgb(color).map(|(r, g, b)| Color::Rgb(r, g, b));
    let accent = context.theme.accent;
    let truecolor_accent = rgb(accent).unwrap_or(accent);
    let canvas = rgb(context.theme.canvas).unwrap_or(Color::Rgb(0, 0, 0));
    let ansi = context.capabilities.color == ColorCapability::Ansi;
    let area = grid.intersection(buffer.area);
    for y in area.y..area.bottom() {
        let row = f32::from((y - grid.y) % (tile_height + HOME_TILE_GAP)) + 0.5;
        let mut x = area.x;
        while x < area.right() {
            let point = (x, y);
            let cell = &mut buffer[point];
            let column = f32::from(x) + 0.5;
            x = x.saturating_add(cell.cell_width().max(1));
            // Keep both the terminal's image packets and wide glyphs intact.
            if cell.symbol() != " " || cell.diff_option != CellDiffOption::None {
                continue;
            }
            let wave = ((column - f32::from(grid.x)) / 9.0).sin();
            let crest = (0.5 + wave * 0.28) * f32::from(tile_height);
            let ribbon = (1.0 - (row - crest).abs() / 1.8).max(0.0);
            let beam = (1.0 - ((column - head) / radius).abs()).max(0.0);
            let glow = selected
                .filter(|tile| tile.contains(point.into()))
                .map_or(0.0, |tile| {
                    let across = (column - f32::from(tile.x)) / f32::from(tile.width);
                    pulse * (1.0 - (across - 0.5).abs())
                });
            let strength = (beam * ribbon).max(glow);
            if strength < if ansi { 0.5 } else { 0.10 } {
                continue;
            }
            let background = if cell.modifier.contains(Modifier::REVERSED) {
                &mut cell.fg
            } else {
                &mut cell.bg
            };
            *background = if ansi {
                accent
            } else {
                Color::lerp(
                    &rgb(*background).unwrap_or(canvas),
                    &truecolor_accent,
                    strength * 0.58,
                )
            };
        }
    }
}
