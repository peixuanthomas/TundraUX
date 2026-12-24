use std::path::{Path, PathBuf};

use tundra_sdk::files::{ExplorerTransferMode, FileSelection};

use crate::components::{
    ListNavigation, ListPointerSelection, ListViewport, Scrollbar, ScrollbarLayout,
};
use crate::{KeyInput, KeyModifiers, MouseButton, MouseInput, MouseKind, ScrollDirection};

use super::{ExplorerFocus, ExplorerLayout, ExplorerViewModel};

type Cell = (u16, u16);

#[derive(Clone, Copy)]
pub struct ExplorerRows<'a> {
    pub len: usize,
    pub path: &'a dyn Fn(usize) -> &'a Path,
}

impl ExplorerRows<'_> {
    fn position(self, target: &Path, hint: usize) -> Option<usize> {
        if hint < self.len && (self.path)(hint) == target {
            Some(hint)
        } else {
            (0..self.len).find(|&index| (self.path)(index) == target)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileCursor {
    path: PathBuf,
    index: usize,
}

impl FileCursor {
    fn at(rows: ExplorerRows<'_>, index: usize) -> Self {
        Self {
            path: (rows.path)(index).to_owned(),
            index,
        }
    }

    fn position(&self, rows: ExplorerRows<'_>) -> Option<usize> {
        rows.position(&self.path, self.index)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScrollList {
    Files,
    Locations,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileDrag {
    origin: Cell,
    revision: u64,
    sources: Vec<PathBuf>,
    active: bool,
    destination: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerTransfer {
    pub sources: Vec<PathBuf>,
    pub destination: PathBuf,
    pub mode: ExplorerTransferMode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerInteraction {
    pub focus: ExplorerFocus,
    cursor: Option<FileCursor>,
    anchor: Option<FileCursor>,
    files_offset: usize,
    follows_focus: bool,
    location: Option<String>,
    locations_offset: Option<usize>,
    scrollbar: Option<(ScrollList, u16)>,
    drag: Option<FileDrag>,
}

impl Default for ExplorerInteraction {
    fn default() -> Self {
        Self {
            focus: ExplorerFocus::Files,
            cursor: None,
            anchor: None,
            files_offset: 0,
            follows_focus: true,
            location: None,
            locations_offset: None,
            scrollbar: None,
            drag: None,
        }
    }
}

impl ExplorerInteraction {
    pub fn apply(
        &self,
        model: &mut ExplorerViewModel,
        rows: ExplorerRows<'_>,
        selected: Option<&Path>,
    ) {
        model.focus = self.focus;
        model.selected_index = self.focused_index(rows, selected);
        model.viewport_offset = self.files_offset;
        model.viewport_follows_focus = self.follows_focus;
        model.quick_location_viewport_offset = self.locations_offset;
    }

    pub fn focused_index(&self, rows: ExplorerRows<'_>, selected: Option<&Path>) -> Option<usize> {
        self.cursor
            .as_ref()
            .and_then(|cursor| cursor.position(rows))
            .or_else(|| selected.and_then(|path| rows.position(path, 0)))
            .or_else(|| (rows.len > 0).then_some(0))
    }

    pub fn switch_selection_mode(
        &mut self,
        rows: ExplorerRows<'_>,
        selected: Option<&Path>,
    ) -> Option<PathBuf> {
        self.cancel_pointer();
        let cursor = self
            .focused_index(rows, selected)
            .map(|index| FileCursor::at(rows, index));
        self.anchor.clone_from(&cursor);
        let cursor = cursor?;
        let current = cursor.path.clone();
        self.cursor = Some(cursor);
        self.focus = ExplorerFocus::Files;
        self.reveal_focus();
        Some(current)
    }

    pub fn focus_selected(&mut self) {
        self.cursor = None;
        self.anchor = None;
        self.follows_focus = true;
    }

    pub fn reset_files(&mut self) {
        self.focus_selected();
        self.files_offset = 0;
        self.cancel_pointer();
    }

    pub fn follow_files(&mut self, offset: usize) {
        self.files_offset = offset;
        self.follows_focus = true;
    }

    pub fn scroll_files(&mut self, offset: usize) {
        self.files_offset = offset;
        self.follows_focus = false;
    }

    pub fn reveal_focus(&mut self) {
        self.follows_focus = true;
    }

    pub fn layout_focus(&mut self, focus: ExplorerFocus, layout: &ExplorerLayout) {
        self.focus = focus;
        if focus == ExplorerFocus::Sidebar {
            self.locations_offset = None;
        } else if focus == ExplorerFocus::Files {
            self.follow_files(layout.visible_start);
        }
    }

    pub fn location_index(&self, model: &ExplorerViewModel) -> Option<usize> {
        let locations = &model.quick_locations;
        let find = |predicate: &dyn Fn(&super::ExplorerQuickLocationViewModel) -> bool| {
            locations
                .iter()
                .position(|location| location.enabled && predicate(location))
        };
        find(&|location| Some(location.id.as_str()) == self.location.as_deref())
            .or_else(|| find(&|location| location.current))
            .or_else(|| find(&|_| true))
    }

    pub fn remember_location(&mut self, id: String) {
        self.location = Some(id);
        self.locations_offset = None;
    }

    pub fn navigate_location(&mut self, key: &KeyInput, model: &ExplorerViewModel) {
        let locations = &model.quick_locations;
        let Some(movement) = ListNavigation::from_key(key) else {
            return;
        };
        let current = self.location_index(model).unwrap_or(0);
        let enabled = |index: usize| locations[index].enabled;
        let target = movement
            .target(current, locations.len(), 1, enabled)
            .or_else(|| match movement {
                ListNavigation::Previous => {
                    ListNavigation::Last.target(current, locations.len(), 1, enabled)
                }
                ListNavigation::Next => {
                    ListNavigation::First.target(current, locations.len(), 1, enabled)
                }
                _ => None,
            });
        if let Some(target) = target {
            self.remember_location(locations[target].id.clone());
        }
    }

    pub fn navigation_key(key: &KeyInput) -> bool {
        !(key.modifiers.alt || key.modifiers.meta || key.modifiers.hyper)
            && ListNavigation::from_key(key).is_some()
    }

    pub fn navigate(
        &mut self,
        key: &KeyInput,
        layout: &ExplorerLayout,
        model: &ExplorerViewModel,
        rows: ExplorerRows<'_>,
    ) -> Option<FileSelection> {
        let current = model.selected_index?;
        let movement = ListNavigation::from_key(key)?;
        let target = movement.index(current, rows.len, layout.visible_capacity);
        let primary = key.modifiers.is_control() || key.modifiers.super_key;
        let selection = if key.modifiers.shift {
            Some(ListPointerSelection::Range { additive: primary })
        } else if primary || model.selection_mode {
            None
        } else {
            Some(ListPointerSelection::Single)
        };
        self.follow_files(layout.visible_start);
        self.choose(rows, current, target, selection)
    }

    pub fn toggle_focused(
        &mut self,
        rows: ExplorerRows<'_>,
        index: usize,
    ) -> Option<FileSelection> {
        self.reveal_focus();
        self.choose(rows, index, index, Some(ListPointerSelection::Toggle))
    }

    pub fn click_row(
        &mut self,
        rows: ExplorerRows<'_>,
        previous: Option<usize>,
        index: usize,
        modifiers: KeyModifiers,
        macos: bool,
        selection_mode: bool,
    ) -> Option<FileSelection> {
        let primary = modifiers.is_control() || macos && modifiers.super_key;
        let range = modifiers.shift && !selection_mode;
        let selection = ListPointerSelection::for_multi(range, primary, selection_mode);
        self.choose(rows, previous.unwrap_or(index), index, Some(selection))
    }

    pub fn set_anchor_to_focus(&mut self, rows: ExplorerRows<'_>, index: Option<usize>) {
        self.anchor = index.map(|index| FileCursor::at(rows, index));
    }

    pub fn clear_anchor(&mut self) {
        self.anchor = None;
    }

    fn choose(
        &mut self,
        rows: ExplorerRows<'_>,
        current: usize,
        target: usize,
        selection: Option<ListPointerSelection>,
    ) -> Option<FileSelection> {
        let cursor = FileCursor::at(rows, target);
        let event = match selection {
            Some(gesture @ (ListPointerSelection::Single | ListPointerSelection::Toggle)) => {
                self.anchor = Some(cursor.clone());
                Some(if gesture == ListPointerSelection::Toggle {
                    FileSelection::Toggle(cursor.path.clone())
                } else {
                    FileSelection::Replace(cursor.path.clone())
                })
            }
            None => {
                self.anchor
                    .get_or_insert_with(|| FileCursor::at(rows, current));
                None
            }
            Some(ListPointerSelection::Range { additive }) => {
                let anchor = self
                    .anchor
                    .as_ref()
                    .and_then(|anchor| anchor.position(rows))
                    .unwrap_or_else(|| {
                        self.anchor = Some(FileCursor::at(rows, current));
                        current
                    });
                Some(FileSelection::Range {
                    paths: (anchor.min(target)..=anchor.max(target))
                        .map(|index| (rows.path)(index).to_owned())
                        .collect(),
                    additive,
                })
            }
        };
        self.cursor = Some(cursor);
        event
    }

    pub fn cancel_pointer(&mut self) {
        self.drag = None;
        self.scrollbar = None;
    }

    pub fn has_pointer_capture(&self) -> bool {
        self.drag.is_some() || self.scrollbar.is_some()
    }

    pub fn begin_drag(&mut self, origin: Cell, revision: u64, sources: Vec<PathBuf>) {
        self.drag = (!sources.is_empty()).then_some(FileDrag {
            origin,
            revision,
            sources,
            active: false,
            destination: None,
        });
    }

    pub fn track_drag(&mut self, point: Cell, revision: u64, destination: Option<PathBuf>) {
        if let Some(drag) = &mut self.drag {
            if drag.revision != revision {
                self.drag = None;
            } else if drag.active || drag.origin != point {
                drag.active = true;
                drag.destination = destination.filter(|_| drag.origin != point);
            }
        }
    }

    pub fn drop_target(&self, revision: u64) -> Option<&Path> {
        self.drag
            .as_ref()
            .filter(|drag| drag.revision == revision)?
            .destination
            .as_deref()
    }

    pub fn finish_drag(
        &mut self,
        point: Cell,
        revision: u64,
        destination: Option<PathBuf>,
        modifiers: KeyModifiers,
        macos: bool,
    ) -> Option<ExplorerTransfer> {
        let drag = self
            .drag
            .take()
            .filter(|drag| drag.active && drag.revision == revision && drag.origin != point)?;
        let copy = if macos {
            modifiers.alt
        } else {
            modifiers.is_control()
        };
        Some(ExplorerTransfer {
            sources: drag.sources,
            destination: destination?,
            mode: if copy {
                ExplorerTransferMode::Copy
            } else {
                ExplorerTransferMode::Move
            },
        })
    }

    pub fn scroll_pointer(
        &mut self,
        mouse: MouseInput,
        layout: &ExplorerLayout,
        model: &ExplorerViewModel,
    ) -> bool {
        let point = mouse.coordinates();
        let files = layout.scrollbar.map(|bar| ScrollbarLayout {
            target: ScrollList::Files,
            track: bar.track,
            thumb: bar.thumb,
            content_len: model.entry_count(),
            viewport_len: layout.visible_capacity,
            offset: layout.visible_start,
            horizontal: false,
        });
        let locations = layout.quick_location_scrollbar.map(|track| {
            let bar = Scrollbar::new(
                model.quick_locations.len(),
                layout.quick_location_visible_capacity,
                layout.quick_location_visible_start,
            );
            let (offset, height) = bar.thumb_range(track);
            ScrollbarLayout {
                target: ScrollList::Locations,
                track,
                thumb: ratatui::layout::Rect::new(track.x, track.y + offset, 1, height),
                content_len: bar.content_len,
                viewport_len: bar.viewport_len,
                offset: bar.offset,
                horizontal: false,
            }
        });
        match mouse.kind {
            MouseKind::Down(MouseButton::Left) => {
                let Some(bar) = locations
                    .into_iter()
                    .chain(files)
                    .find(|bar| bar.hit_test(point))
                else {
                    return false;
                };
                let grab = if (bar.thumb.y..bar.thumb.bottom()).contains(&point.1) {
                    bar.grab_at(point)
                } else {
                    let grab = bar.thumb.height / 2;
                    self.set_offset(bar.target, bar.offset_at(point, grab));
                    grab
                };
                self.drag = None;
                self.scrollbar = Some((bar.target, grab));
            }
            MouseKind::Drag(MouseButton::Left) => {
                let Some((target, grab)) = self.scrollbar else {
                    return false;
                };
                if let Some(bar) = [files, locations]
                    .into_iter()
                    .flatten()
                    .find(|bar| bar.target == target)
                {
                    self.set_offset(target, bar.offset_at(point, grab));
                } else {
                    self.scrollbar = None;
                }
            }
            MouseKind::Up(MouseButton::Left) => return self.scrollbar.take().is_some(),
            MouseKind::Scroll(direction) if layout.panel.contains(point.into()) => {
                self.cancel_pointer();
                let delta = match direction {
                    ScrollDirection::Up => -1,
                    ScrollDirection::Down => 1,
                    _ => return false,
                };
                if let Some(bar) = locations.filter(|_| {
                    layout
                        .sidebar
                        .is_some_and(|area| area.contains(point.into()))
                }) {
                    let view = ListViewport::new(
                        bar.content_len,
                        bar.viewport_len,
                        bar.offset.saturating_add_signed(delta),
                    );
                    self.set_offset(bar.target, view.start());
                } else {
                    let offset = layout.visible_start.saturating_add_signed(delta * 3);
                    self.scroll_files(
                        ListViewport::new(model.entry_count(), layout.visible_capacity, offset)
                            .start(),
                    );
                }
            }
            _ => return false,
        }
        true
    }

    fn set_offset(&mut self, target: ScrollList, offset: usize) {
        match target {
            ScrollList::Files => self.scroll_files(offset),
            ScrollList::Locations => self.locations_offset = Some(offset),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Key, explorer_layout};
    use ratatui::layout::Rect;

    #[test]
    fn row_focus_range_and_pointer_use_native_ids_after_reorder() {
        let paths = [
            Path::new("a"),
            Path::new("中文e\u{301}"),
            Path::new("other"),
        ];
        let rows = ExplorerRows {
            len: paths.len(),
            path: &|index| paths[index],
        };
        let mut interaction = ExplorerInteraction::default();
        let mut model = ExplorerViewModel::new("/files", Vec::new(), None);
        model.set_entry_window(0, rows.len, std::iter::empty());
        interaction.apply(&mut model, rows, Some(paths[0]));
        let layout = explorer_layout(Rect::new(0, 0, 108, 20), &model);
        assert_eq!(
            interaction.navigate(
                &KeyInput::with_modifiers(Key::Down, KeyModifiers::CTRL),
                &layout,
                &model,
                rows
            ),
            None
        );

        let reordered = [paths[2], paths[0], paths[1]];
        let rows = ExplorerRows {
            len: reordered.len(),
            path: &|index| reordered[index],
        };
        interaction.apply(&mut model, rows, Some(paths[0]));
        assert_eq!(model.selected_index, Some(2));
        let layout = explorer_layout(Rect::new(0, 0, 180, 50), &model);
        assert_eq!(
            interaction.navigate(
                &KeyInput::with_modifiers(Key::Home, KeyModifiers::SHIFT),
                &layout,
                &model,
                rows
            ),
            Some(FileSelection::Range {
                paths: [paths[0].to_owned(), paths[2].to_owned()].into(),
                additive: false
            })
        );
        for (macos, modifiers, selection) in [
            (
                false,
                KeyModifiers::CTRL,
                FileSelection::Toggle(paths[1].to_owned()),
            ),
            (
                true,
                KeyModifiers {
                    super_key: true,
                    ..KeyModifiers::NONE
                },
                FileSelection::Toggle(paths[1].to_owned()),
            ),
            (
                false,
                KeyModifiers::ALT,
                FileSelection::Replace(paths[1].to_owned()),
            ),
            (
                false,
                KeyModifiers {
                    super_key: true,
                    ..KeyModifiers::NONE
                },
                FileSelection::Replace(paths[1].to_owned()),
            ),
        ] {
            assert_eq!(
                interaction.click_row(rows, Some(0), 2, modifiers, macos, false),
                Some(selection)
            );
        }
        let range = KeyModifiers {
            shift: true,
            ..KeyModifiers::CTRL
        };
        assert_eq!(
            interaction.click_row(rows, Some(2), 1, range, false, false),
            Some(FileSelection::Range {
                paths: [paths[0].to_owned(), paths[1].to_owned()].into(),
                additive: true
            })
        );
        assert_eq!(
            interaction.click_row(rows, Some(1), 2, range, false, true),
            Some(FileSelection::Toggle(paths[1].to_owned()))
        );
    }

    #[test]
    fn dropping_requires_drag_motion_current_rows_and_a_fresh_destination() {
        let mut ui = ExplorerInteraction::default();
        let source = PathBuf::from("/files/source");
        let destination = PathBuf::from("/files/folder");
        for (macos, modifiers, mode) in [
            (false, KeyModifiers::CTRL, ExplorerTransferMode::Copy),
            (true, KeyModifiers::ALT, ExplorerTransferMode::Copy),
            (false, KeyModifiers::ALT, ExplorerTransferMode::Move),
        ] {
            ui.begin_drag((0, 0), 1, vec![source.clone()]);
            ui.track_drag((0, 1), 1, Some(destination.clone()));
            assert_eq!(ui.drop_target(1), Some(destination.as_path()));
            assert_eq!(
                ui.finish_drag((0, 1), 1, Some(destination.clone()), modifiers, macos),
                Some(ExplorerTransfer {
                    sources: vec![source.clone()],
                    destination: destination.clone(),
                    mode
                })
            );
            assert_eq!(
                ui.finish_drag((0, 1), 1, Some(destination.clone()), modifiers, macos),
                None
            );
        }
        for (motion, revision, cancelled) in [(false, 1, false), (true, 2, false), (true, 1, true)]
        {
            ui.begin_drag((0, 0), 1, vec![source.clone()]);
            if motion {
                ui.track_drag((0, 1), 1, Some(destination.clone()));
            }
            if cancelled {
                ui.cancel_pointer();
            }
            assert_eq!(
                ui.finish_drag(
                    (0, 1),
                    revision,
                    Some(destination.clone()),
                    KeyModifiers::NONE,
                    false
                ),
                None
            );
        }
    }
}
