use super::*;

impl Rules {
    pub(super) fn matches_editor(&self, path: &Path, associations: Associations<'_>) -> bool {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            return false;
        };
        associations.extensions.iter().any(|extension| {
            let extension = extension.as_bytes();
            let (stem, suffix) = name
                .as_bytes()
                .split_at(name.len().saturating_sub(extension.len()));
            (stem.ends_with(b".") && suffix.eq_ignore_ascii_case(extension))
                || (extension.eq_ignore_ascii_case(b"log") && (self.types.log)(path))
        }) || (associations.defaults && (self.types.named_document)(path))
    }

    pub(super) fn open(&self, file: OpenFile<'_>) -> OpenDecision {
        use ExplorerOpenTarget::*;
        if file.trash {
            return OpenDecision::RestoreFirst;
        }
        let row = file.row;
        if row.policy == OpenPolicy::Blocked {
            return OpenDecision::Blocked;
        }
        let regular = row.kind == ExplorerEntryKind::File;
        let pdf = regular && (self.types.pdf)(row.path);
        let target = if regular && file.archive {
            Archive
        } else if regular
            && (file.editor_requested || pdf || self.matches_editor(row.path, file.associations))
        {
            Editor
        } else if regular && (self.types.html)(row.path) {
            Html
        } else if regular && (self.types.audio)(row.path) {
            Music
        } else {
            SystemDefault
        };
        if row.policy != OpenPolicy::System {
            let script = row.policy == OpenPolicy::Script
                && (file.editor_requested
                    || row
                        .path
                        .extension()
                        .and_then(|value| value.to_str())
                        .is_some_and(|suffix| {
                            ["sh", "bash", "zsh", "ksh"]
                                .iter()
                                .any(|shell| suffix.eq_ignore_ascii_case(shell))
                        }));
            let preview = target == Editor
                && (pdf
                    || script
                    || (self.types.read_only)(row.path)
                    || (self.types.log)(row.path));
            if target != Archive && !preview {
                return OpenDecision::Open(Launcher);
            }
        }
        if row.kind == ExplorerEntryKind::Directory {
            OpenDecision::Navigate
        } else {
            OpenDecision::Open(target)
        }
    }

    pub(super) fn playable(
        &self,
        state: &BrowserState,
        entries: Directory<'_>,
        associations: Associations<'_>,
    ) -> bool {
        let selected = selection::selected(state);
        if selected.count() < 2 || state.current_location.is_trash() {
            return false;
        }
        let mut count = 0;
        for row in (0..entries.len)
            .map(entries.get)
            .filter(|row| selected.contains(row.path))
        {
            if self.open(OpenFile {
                row,
                associations,
                editor_requested: false,
                archive: false,
                trash: false,
            }) != OpenDecision::Open(ExplorerOpenTarget::Music)
            {
                return false;
            }
            count += 1;
        }
        count == selected.count()
    }
}
