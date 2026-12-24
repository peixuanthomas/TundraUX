use super::*;

pub(super) fn selected(state: &BrowserState) -> Selected<'_> {
    if state.selection_cleared {
        Selected::Empty
    } else if !state.selected_paths.is_empty() {
        Selected::Explicit(&state.selected_paths)
    } else if !state.selection_mode {
        state
            .implicit_selection
            .as_deref()
            .map_or(Selected::Empty, Selected::Implicit)
    } else {
        Selected::Empty
    }
}

pub(super) fn select(state: &mut BrowserState, entries: Directory<'_>, selection: FileSelection) {
    let paths = || (0..entries.len).map(|index| (entries.get)(index).path);
    match selection {
        FileSelection::Replace(path) if paths().any(|entry| entry == path) => {
            state.selected_paths.clear();
            state.selected_paths.insert(path);
        }
        FileSelection::Toggle(path) if paths().any(|entry| entry == path) => {
            keep_implicit_selection(state);
            if !state.selected_paths.remove(&path) {
                state.selected_paths.insert(path);
            }
        }
        FileSelection::Range {
            paths: range,
            additive,
        } => {
            if range.is_empty()
                || paths().filter(|path| range.contains(*path)).count() != range.len()
            {
                return;
            }
            if additive {
                keep_implicit_selection(state);
                state.selected_paths.extend(range);
            } else {
                state.selected_paths = range;
            }
        }
        _ => return,
    }
    state.selection_cleared = state.selected_paths.is_empty();
}

fn keep_implicit_selection(state: &mut BrowserState) {
    if let Selected::Implicit(path) = selected(state) {
        state.selected_paths.insert(path.to_owned());
    }
}

pub(super) fn toggle_mode(
    state: &mut BrowserState,
    entries: Directory<'_>,
    current: Option<PathBuf>,
) {
    state.selection_mode = !state.selection_mode;
    if !state.selection_mode {
        state.selected_paths.clear();
        state.implicit_selection =
            current.filter(|path| (0..entries.len).any(|index| (entries.get)(index).path == path));
    }
    state.selection_cleared = state.selection_mode && state.selected_paths.is_empty();
}

pub(super) fn batch(state: &mut BrowserState, entries: Directory<'_>, invert: bool) {
    let current = selected(state);
    state.selected_paths = (0..entries.len)
        .map(|index| (entries.get)(index).path)
        .filter(|path| !invert || !current.contains(path))
        .map(Path::to_owned)
        .collect();
    state.selection_cleared = state.selected_paths.is_empty();
}
