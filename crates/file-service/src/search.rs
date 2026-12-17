use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerSearchRequest {
    root: PathBuf,
    filter: tundra_sdk::files::SearchFilter,
    rules: &'static dyn BrowserRules,
    revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExplorerSearchResults {
    pub entries: Vec<ExplorerEntry>,
    pub skipped: usize,
}

impl ExplorerState {
    pub fn subfolder_search(&self) -> Option<ExplorerSearchRequest> {
        let filter = self.rules.recursive_query(self)?;
        Some(ExplorerSearchRequest {
            root: self.current_path.clone(),
            filter,
            rules: self.rules,
            revision: self.search_revision,
        })
    }

    pub fn invalidate_subfolder_search(&mut self) {
        self.search_revision = self.search_revision.wrapping_add(1);
        self.subfolder_results = Default::default();
    }
}

impl ExplorerController {
    pub fn search_subfolders(
        &self,
        request: &ExplorerSearchRequest,
        session: &AuthSession,
        platform: &dyn Platform,
        cancelled: &AtomicBool,
    ) -> ExplorerSearchResults {
        let mut result = ExplorerSearchResults::default();
        let mut directories = vec![request.root.clone()];
        while let Some(directory) = directories.pop() {
            if cancelled.load(Ordering::Acquire) {
                break;
            }
            if self
                .file_service
                .authorize(Some(session), PermissionAction::ReadFile, &directory)
                .is_err()
                || !platform.file_attributes(&directory).is_ok_and(|attr| {
                    attr.is_dir && !attr.symlink && !attr.junction && !attr.reparse_point
                })
            {
                result.skipped += 1;
                continue;
            }
            let Ok(listing) = platform.read_directory(&directory) else {
                result.skipped += 1;
                continue;
            };
            result.skipped += listing.warnings.len();
            for entry in listing.entries {
                if cancelled.load(Ordering::Relaxed) {
                    return result;
                }
                let Some(attr) = &entry.attributes else {
                    continue;
                };
                let verdict = request.rules.search_match(
                    &request.filter,
                    &entry.name,
                    attr.hidden,
                    attr.system,
                );
                if verdict == SearchMatch::Skip {
                    continue;
                }
                if attr.is_dir && !attr.symlink && !attr.junction && !attr.reparse_point {
                    directories.push(entry.path.clone());
                }
                // The ordinary directory listing already supplies the root's matches.
                if directory != request.root && verdict == SearchMatch::Include {
                    result.entries.push(ExplorerEntry::from_metadata(
                        entry.path,
                        entry.name,
                        entry.attributes,
                        entry.open_policy,
                    ));
                }
            }
        }
        result
    }
}
