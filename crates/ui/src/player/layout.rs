use super::PlayerController;
use crate::components::{SidebarWorkspaceLayout, right_track};
use ratatui::layout::{Margin, Rect};
use tundra_sdk::media::{Control, Player};

pub(super) struct Regions {
    pub toolbar: Rect,
    pub heading: Rect,
    pub queue: Rect,
    pub actions: Rect,
    pub playback: Rect,
}

pub(super) fn regions(area: Rect) -> Regions {
    let stacked = area.width < 106;
    let inner = area.inner(Margin::new(if stacked { 1 } else { 2 }, 0));
    let (list, playback) = if stacked {
        let rows = (inner.height / 3).clamp(7, 13);
        SidebarWorkspaceLayout::split_rows(inner, 0, inner.height.saturating_sub(rows))
    } else {
        let width = inner.width.saturating_sub(4) / 2;
        SidebarWorkspaceLayout::split_columns(inner, inner.width - 2 * width, width)
    };
    let toolbar = if stacked {
        Rect::new(inner.x, inner.y, inner.width, 2).intersection(inner)
    } else {
        line(inner, 1)
    };
    let heading = line(list, 3);
    let actions = line(
        list,
        list.height.saturating_sub(if stacked { 1 } else { 4 }),
    );
    let queue = Rect::new(
        list.x,
        heading.bottom(),
        list.width,
        actions
            .y
            .saturating_sub(heading.bottom() + u16::from(!stacked)),
    );
    Regions {
        toolbar,
        heading,
        queue,
        actions,
        playback,
    }
}

pub fn capacity(area: Rect) -> usize {
    usize::from(regions(area).queue.height)
}

impl Regions {
    pub(super) fn playback_rows(&self) -> [Rect; 7] {
        let area = self.playback;
        if area.height < 16 {
            let extra = area.height.saturating_sub(7);
            return std::array::from_fn(|i| line(area, i as u16 + extra * i as u16 / 6));
        }
        let start = (area.height - 16) / 2;
        [
            start + 3,
            start + 5,
            start + 6,
            start + 8,
            start + 10,
            start + 12,
            area.height - 2,
        ]
        .map(|y| line(area, y))
    }
}

fn line(area: Rect, y: u16) -> Rect {
    Rect::new(area.x, area.y.saturating_add(y), area.width, 1).intersection(area)
}

pub fn layout(area: Rect, model: &Player, view: &PlayerController) -> Vec<(Control, Rect)> {
    use Control::*;
    let regions = regions(area);
    let Regions {
        toolbar,
        queue,
        actions,
        ..
    } = regions;
    let mut controls = Vec::new();
    if toolbar.height == 2 {
        buttons(&mut controls, line(toolbar, 0), &[Open, Folder]);
        buttons(&mut controls, line(toolbar, 1), &[Mode, Output]);
    } else {
        buttons(&mut controls, toolbar, &[Open, Folder, Mode, Output]);
    }
    let visible = usize::from(queue.height);
    let offset = view.list_offset(model, area);
    let scroll = model.list_len() > visible;
    for (row, index) in (offset..model.list_len()).take(visible).enumerate() {
        let mut rect = line(queue, row as u16);
        if scroll {
            rect.width = rect.width.saturating_sub(2);
        }
        controls.push((model.row(index), rect));
    }
    if scroll {
        controls.push((Scroll, right_track(queue)));
    }
    if model.devices_open {
        buttons(&mut controls, actions, &[Refresh, Back]);
    } else {
        buttons(&mut controls, actions, &[MoveUp, MoveDown, Remove, Clear]);
    }
    let [_, _, _, seek, transport, mut volume, _] = regions.playback_rows();
    controls.push((Seek, seek));
    buttons(&mut controls, transport, &[Previous, Toggle, Next, Stop]);
    let mute_width = volume.width.min(11);
    volume.width = volume.width.saturating_sub(mute_width + 2);
    controls.push((Volume, volume));
    controls.push((
        Mute,
        Rect::new(
            regions.playback.right() - mute_width,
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
    // Leave at least 11 columns for the last queue action in the smallest pane.
    let gap = if row.width < 47 { 1 } else { 2 };
    let width = row.width.saturating_sub((n - 1) * gap);
    for (index, item) in items.iter().enumerate() {
        let i = index as u16;
        let start = u32::from(width) * u32::from(i) / u32::from(n);
        let end = u32::from(width) * u32::from(i + 1) / u32::from(n);
        let x = row.x.saturating_add(start as u16 + i * gap);
        controls.push((*item, Rect::new(x, row.y, (end - start) as u16, row.height)));
    }
}
