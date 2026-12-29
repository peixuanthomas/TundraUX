mod listing;
mod open;
mod selection;
#[cfg(test)]
mod tests;
pub(crate) use open::{association_suffixes, default_handler, effective_handler};

use std::path::{Path, PathBuf};
use tundra_sdk::files::*;
use tundra_sdk::settings::{
    ExplorerConfig, ExplorerDateZone, ExplorerSizeFormat, ExplorerSortDirection, ExplorerSortField,
};

#[derive(Debug)]
pub struct Rules {
    types: FileTypes,
}

pub const fn rules(types: FileTypes) -> Rules {
    Rules { types }
}

fn prompt(queue: &ConflictQueue) -> Option<ExplorerConflict> {
    let (source, target) = queue.remaining.front()?;
    Some(ExplorerConflict {
        source: source.clone(),
        target: target.clone(),
        remaining: queue.remaining.len(),
    })
}

impl BrowserRules for Rules {
    fn begin_conflicts(
        &self,
        state: &BrowserState,
        targets: Vec<(PathBuf, PathBuf)>,
    ) -> Option<(ExplorerConflict, ConflictQueue)> {
        if !state.confirm_name_conflicts {
            return None;
        }
        let queue = ConflictQueue {
            remaining: targets.into(),
            resolutions: Default::default(),
        };
        Some((prompt(&queue)?, queue))
    }

    fn resolve_conflict(
        &self,
        queue: &mut ConflictQueue,
        action: ExplorerConflictAction,
        apply_to_all: bool,
    ) -> ConflictStep {
        if action == ExplorerConflictAction::Cancel {
            return ConflictStep::Cancel;
        }
        while let Some((_, target)) = queue.remaining.pop_front() {
            queue.resolutions.insert(target, action);
            if !apply_to_all {
                break;
            }
        }
        prompt(queue).map_or(ConflictStep::Ready, ConflictStep::Prompt)
    }

    fn start(&self, path: PathBuf, config: ExplorerConfig) -> BrowserState {
        BrowserState {
            current_location: ExplorerLocation::Directory(path.clone()),
            current_path: path,
            config,
            implicit_selection: None,
            selected_paths: Default::default(),
            selection_mode: false,
            selection_cleared: false,
            back_history: Vec::new(),
            forward_history: Vec::new(),
            query: String::new(),
            include_subfolders: false,
        }
    }

    fn drop_destination(&self, state: &BrowserState, site: DropSite<'_>) -> Option<PathBuf> {
        match site {
            DropSite::Item {
                path,
                kind: ExplorerEntryKind::Directory,
            }
            | DropSite::Location {
                path,
                enabled: true,
                trash: false,
            } => Some(path.to_owned()),
            DropSite::Ancestor(path) => state
                .current_location
                .path()
                .filter(|parent| parent.starts_with(path))
                .map(|_| path.to_owned()),
            DropSite::Background => state.current_location.path().map(Path::to_owned),
            _ => None,
        }
    }

    fn deletion(&self, state: &BrowserState) -> BrowserEffect {
        if state.current_location.is_trash() {
            BrowserEffect::FilesystemRequired
        } else {
            BrowserEffect::Delete {
                confirm: state.confirm_delete,
            }
        }
    }

    fn selected<'a>(&self, state: &'a BrowserState) -> Selected<'a> {
        selection::selected(state)
    }

    fn project(
        &self,
        state: &mut BrowserState,
        entries: Directory<'_>,
        reveal: Option<&Path>,
        picker: Option<&dyn Fn(&Path) -> bool>,
    ) -> Vec<usize> {
        listing::project(state, entries, reveal, picker)
    }

    fn recursive_query(&self, state: &BrowserState) -> Option<SearchFilter> {
        (state.include_subfolders && !state.query.is_empty() && !state.current_location.is_trash())
            .then(|| listing::filter(state))
    }

    fn search_match(
        &self,
        filter: &SearchFilter,
        name: &str,
        hidden: bool,
        system: bool,
    ) -> SearchMatch {
        listing::search_match(filter, name, hidden, system)
    }

    fn editor_document(&self, path: &Path, associations: Associations<'_>) -> bool {
        self.matches_editor(path, associations)
    }

    fn route(&self, file: OpenFile<'_>) -> OpenDecision {
        self.open(file)
    }

    fn batch_target(
        &self,
        state: &BrowserState,
        entries: Directory<'_>,
        associations: Associations<'_>,
    ) -> Option<ExplorerOpenTarget> {
        self.batch(state, entries, associations)
    }

    fn arrived(
        &self,
        state: &mut BrowserState,
        location: ExplorerLocation,
        navigation: Navigation,
    ) {
        if let ExplorerLocation::Directory(path) = &location {
            state.current_path.clone_from(path);
        }
        let previous = std::mem::replace(&mut state.current_location, location);
        match navigation {
            Navigation::Refresh => return,
            Navigation::New if previous != state.current_location => {
                state.back_history.push(previous);
                state.forward_history.clear();
            }
            Navigation::New => {}
            Navigation::Back => {
                state.back_history.pop();
                state.forward_history.push(previous);
            }
            Navigation::Forward => {
                state.forward_history.pop();
                state.back_history.push(previous);
            }
        }
        state.query.clear();
        state.selected_paths.clear();
        state.implicit_selection = None;
        state.selection_cleared = false;
    }

    fn update(
        &self,
        state: &mut BrowserState,
        entries: Directory<'_>,
        command: ExplorerCommand,
    ) -> BrowserEffect {
        use BrowserEffect as Do;
        use ExplorerCommand::*;
        let trash = state.current_location.is_trash();
        if trash
            && matches!(
                command,
                OpenParent
                    | NewFolder(_)
                    | NewTextFile(_)
                    | Rename(_)
                    | ConfirmDelete
                    | Copy
                    | Cut
                    | Paste
                    | TransferSelection { .. }
                    | ResolveConflict { .. }
            )
        {
            return Do::FilesystemRequired;
        }
        let refresh_search = Do::Project {
            restart_search: true,
            persist: false,
        };
        match command {
            Select(selection) => selection::select(state, entries, selection),
            SelectAll => selection::batch(state, entries, false),
            InvertSelection => selection::batch(state, entries, true),
            ClearSelection | CancelSelectionMode => {
                if command == CancelSelectionMode {
                    state.selection_mode = false;
                }
                state.selected_paths.clear();
                state.selection_cleared = true;
            }
            ToggleSelectionMode { current } => selection::toggle_mode(state, entries, current),
            Search(query) => {
                if query != state.query {
                    state.query = query;
                    return refresh_search;
                }
            }
            ToggleSubfolders => {
                if !trash {
                    state.include_subfolders = !state.include_subfolders;
                    return refresh_search;
                }
            }
            ToggleHidden
            | ToggleSystem
            | ToggleExtensions
            | ToggleFoldersFirst
            | ToggleCaseSensitiveSort
            | ToggleSidebar
            | SetSort(_)
            | ToggleSizeFormat
            | ToggleDateZone
            | ToggleDeleteConfirmation
            | ToggleConflictConfirmation => return change_setting(&mut state.config, command),
            OpenParent => {
                return state.current_path.parent().map_or(Do::NoParent, |parent| {
                    Do::Navigate(ExplorerLocation::directory(parent), Navigation::New)
                });
            }
            OpenBack => {
                return state
                    .back_history
                    .last()
                    .cloned()
                    .map_or(Do::NoBack, |location| {
                        Do::Navigate(location, Navigation::Back)
                    });
            }
            OpenForward => {
                return state
                    .forward_history
                    .last()
                    .cloned()
                    .map_or(Do::NoForward, |location| {
                        Do::Navigate(location, Navigation::Forward)
                    });
            }
            Navigate(path) => {
                return Do::Navigate(ExplorerLocation::Directory(path), Navigation::New);
            }
            NavigateTrash => return Do::Navigate(ExplorerLocation::Trash, Navigation::New),
            OpenSelected => return Do::Open(OpenIntent::Default),
            OpenSelectedInEditor => return Do::Open(OpenIntent::Editor),
            ExtractSelected => return Do::Open(OpenIntent::Extract),
            Refresh => return Do::Refresh,
            NewFolder(name) => return Do::NewFolder(name),
            NewTextFile(name) => return Do::NewTextFile(name),
            Rename(name) => return Do::Rename(name),
            DeleteToTrash => return self.deletion(state),
            ConfirmDelete => return Do::ConfirmDelete,
            DumpTrash => return Do::DumpTrash,
            ConfirmDumpTrash => return Do::ConfirmDumpTrash,
            RestoreSelected => return Do::Restore(None),
            RestoreSelectedToDirectory(path) => return Do::Restore(Some(path)),
            ResolveRestoreConflict(action) => return Do::ResolveRestoreConflict(action),
            Copy => return Do::Copy,
            Cut => return Do::Cut,
            Paste => return Do::Paste,
            Undo => return Do::Undo,
            TransferSelection {
                sources,
                destination,
                mode,
            } => {
                let selected = selection::selected(state);
                let live = (0..entries.len)
                    .map(|index| (entries.get)(index).path)
                    .filter(|path| selected.contains(path));
                if !sources.is_empty() && live.eq(sources.iter().map(PathBuf::as_path)) {
                    return Do::Transfer {
                        sources,
                        destination,
                        mode,
                    };
                }
            }
            ResolveConflict {
                action,
                apply_to_all,
            } => {
                return Do::ResolveConflict {
                    action,
                    apply_to_all,
                };
            }
            CancelOperation => return Do::CancelOperation,
        }
        Do::None
    }
}

fn change_setting(config: &mut ExplorerConfig, command: ExplorerCommand) -> BrowserEffect {
    use ExplorerCommand::*;
    match command {
        ToggleHidden => config.show_hidden = !config.show_hidden,
        ToggleSystem => config.show_system = !config.show_system,
        ToggleExtensions => config.show_extensions = !config.show_extensions,
        ToggleFoldersFirst => config.folders_first = !config.folders_first,
        ToggleCaseSensitiveSort => config.case_sensitive_sort = !config.case_sensitive_sort,
        ToggleSidebar => config.show_sidebar = !config.show_sidebar,
        SetSort(field) => {
            use ExplorerSortDirection::*;
            config.sort_direction = if config.sort_field == field {
                match config.sort_direction {
                    Ascending => Descending,
                    Descending => Ascending,
                }
            } else if field == ExplorerSortField::Modified {
                Descending
            } else {
                Ascending
            };
            config.sort_field = field;
        }
        ToggleSizeFormat => {
            config.size_format = match config.size_format {
                ExplorerSizeFormat::HumanBinary => ExplorerSizeFormat::Bytes,
                ExplorerSizeFormat::Bytes => ExplorerSizeFormat::HumanBinary,
            }
        }
        ToggleDateZone => {
            config.date_zone = match config.date_zone {
                ExplorerDateZone::ConfiguredTimezone => ExplorerDateZone::Utc,
                ExplorerDateZone::Utc => ExplorerDateZone::ConfiguredTimezone,
            }
        }
        ToggleDeleteConfirmation => config.confirm_delete = !config.confirm_delete,
        ToggleConflictConfirmation => {
            config.confirm_name_conflicts = !config.confirm_name_conflicts
        }
        _ => unreachable!(),
    }
    match command {
        ToggleHidden | ToggleSystem => BrowserEffect::Project {
            restart_search: true,
            persist: true,
        },
        ToggleFoldersFirst | ToggleCaseSensitiveSort | SetSort(_) => BrowserEffect::Project {
            restart_search: false,
            persist: true,
        },
        _ => BrowserEffect::Persist,
    }
}
