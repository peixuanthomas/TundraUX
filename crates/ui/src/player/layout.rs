use super::PlayerController;
use ratatui::layout::Rect;
use tundra_sdk::media::{Control, Player};

pub fn capacity(area: Rect) -> usize {
    usize::from(area.height.saturating_sub(9))
}

pub(super) fn columns(area: Rect) -> (Rect, Rect) {
    let inner = area.inner(ratatui::layout::Margin::new(2, 0));
    let w = inner.width.saturating_sub(4) / 2;
    (
        Rect::new(inner.x, inner.y, w, inner.height),
        Rect::new(inner.right() - w, inner.y, w, inner.height),
    )
}

pub(super) fn line(area: Rect, y: u16) -> Rect {
    Rect::new(area.x, area.y.saturating_add(y), area.width, 1).intersection(area)
}

pub fn layout(area: Rect, model: &Player, view: &PlayerController) -> Vec<(Control, Rect)> {
    use Control::*;
    let (left, right) = columns(area);
    let mut controls = Vec::new();
    let toolbar = Rect::new(
        left.x,
        left.y,
        right.right().saturating_sub(left.x),
        left.height,
    );
    buttons(
        &mut controls,
        line(toolbar, 1),
        &[Open, Folder, Mode, Output],
    );
    let visible = capacity(area);
    let offset = view.list_offset(model, area);
    let scroll = model.list_len() > visible;
    for (row, index) in (offset..model.list_len()).take(visible).enumerate() {
        let mut rect = line(left, 4 + row as u16);
        if scroll {
            rect.width = rect.width.saturating_sub(2);
        }
        controls.push((model.row(index), rect));
    }
    if scroll {
        controls.push((
            Scroll,
            Rect::new(
                left.right().saturating_sub(1),
                left.y + 4,
                1,
                visible as u16,
            ),
        ));
    }
    let bottom = line(left, left.height.saturating_sub(4));
    if model.devices_open {
        buttons(&mut controls, bottom, &[Refresh, Back]);
    } else {
        buttons(&mut controls, bottom, &[MoveUp, MoveDown, Remove, Clear]);
    }
    let start = right.height.saturating_sub(16) / 2;
    controls.push((Seek, line(right, start + 8)));
    buttons(
        &mut controls,
        line(right, start + 10),
        &[Previous, Toggle, Next, Stop],
    );
    let mut volume = line(right, start + 12);
    let mute_width = volume.width.min(11);
    volume.width = volume.width.saturating_sub(mute_width + 2);
    controls.push((Volume, volume));
    controls.push((
        Mute,
        Rect::new(
            right.right() - mute_width,
            volume.y,
            mute_width,
            volume.height,
        ),
    ));
    controls.retain(|(_, rect)| !rect.is_empty());
    controls
}

fn buttons(controls: &mut Vec<(Control, Rect)>, row: Rect, items: &[Control]) {
    let n = items.len() as u16;
    let gap = 2;
    let width = row.width.saturating_sub((n - 1) * gap);
    for (index, item) in items.iter().enumerate() {
        let i = index as u16;
        let start = u32::from(width) * u32::from(i) / u32::from(n);
        let end = u32::from(width) * u32::from(i + 1) / u32::from(n);
        let x = row.x.saturating_add(start as u16 + i * gap);
        controls.push((*item, Rect::new(x, row.y, (end - start) as u16, row.height)));
    }
}
