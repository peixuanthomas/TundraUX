use super::*;

pub(super) fn selected<'a>(state: &'a BrowserState, focused: Option<&'a Path>) -> Selected<'a> {
    if state.selection_cleared {
        Selected::Empty
    } else if !state.selected_paths.is_empty() {
        Selected::Explicit(&state.selected_paths)
    } else if !state.selection_mode
        && let Some(path) = focused
    {
        Selected::Focus(path)
    } else {
        Selected::Empty
    }
}

pub(super) fn select(
    state: &mut BrowserState,
    entries: Directory<'_>,
    index: usize,
    mode: ExplorerSelectionMode,
) {
    if index >= entries.len {
        return;
    }
    let path = |i| (entries.get)(i).path;
    let focused = (state.selected_index < entries.len).then(|| path(state.selected_index));
    match mode {
        ExplorerSelectionMode::Replace => {
            state.selected_paths.clear();
            state.selected_paths.insert(path(index).to_owned());
            state.selection_anchor = Some(path(index).to_owned());
            state.selection_cleared = false;
        }
        ExplorerSelectionMode::Toggle | ExplorerSelectionMode::FocusOnly => {
            if let Selected::Focus(focus) = selected(state, focused) {
                state.selected_paths.insert(focus.to_owned());
            }
            if mode == ExplorerSelectionMode::Toggle {
                if !state.selected_paths.remove(path(index)) {
                    state.selected_paths.insert(path(index).to_owned());
                }
                state.selection_anchor = Some(path(index).to_owned());
                state.selection_cleared = state.selected_paths.is_empty();
            } else if state.selection_anchor.is_none() {
                state.selection_anchor = focused.map(Path::to_owned);
            }
        }
        ExplorerSelectionMode::Range | ExplorerSelectionMode::AddRange => {
            let anchor = state
                .selection_anchor
                .as_deref()
                .and_then(|anchor| (0..entries.len).find(|&i| path(i) == anchor))
                .unwrap_or_else(|| state.selected_index.min(entries.len - 1));
            state
                .selection_anchor
                .get_or_insert_with(|| path(anchor).to_owned());
            if mode == ExplorerSelectionMode::Range {
                state.selected_paths.clear();
            } else if state.selected_paths.is_empty() && !state.selection_cleared {
                state.selected_paths.extend(focused.map(Path::to_owned));
            }
            state
                .selected_paths
                .extend((anchor.min(index)..=anchor.max(index)).map(|i| path(i).to_owned()));
            state.selection_cleared = false;
        }
    }
    state.selected_index = index;
    state.viewport_follows_focus = true;
}

pub(super) fn batch(state: &mut BrowserState, entries: Directory<'_>, invert: bool) {
    let focused =
        (state.selected_index < entries.len).then(|| (entries.get)(state.selected_index).path);
    let current = selected(state, focused);
    state.selected_paths = (0..entries.len)
        .map(|i| (entries.get)(i).path)
        .filter(|path| !invert || !current.contains(path))
        .map(Path::to_owned)
        .collect();
    state.selection_cleared = state.selected_paths.is_empty();
    state.selection_anchor = focused.map(Path::to_owned);
    if !invert {
        state.viewport_follows_focus = true;
    }
}
