use crate::screens::diagnostics::DebugDiagnosticsViewModel;
use crate::{AppIcon, AssetError, RuntimeAsciiAssets};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeDisplayMode {
    Debug,
    User,
    Auth,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellEntry {
    /// Stable ASCII asset key; presentation labels may change with the locale.
    pub icon_key: Option<String>,
    pub custom_icon: Option<String>,
    pub ico_path: Option<PathBuf>,
    pub label: String,
    pub description: String,
}

impl ShellEntry {
    pub fn new(label: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            icon_key: None,
            custom_icon: None,
            ico_path: None,
            label: label.into(),
            description: description.into(),
        }
    }
    pub fn with_icon_key(mut self, key: impl Into<String>) -> Self {
        self.icon_key = Some(key.into());
        self
    }

    pub fn icon_identity(&self) -> &str {
        self.icon_key.as_deref().unwrap_or(&self.label)
    }
}

#[derive(Debug, Clone)]
pub struct HomeViewModel {
    display_mode: HomeDisplayMode,
    diagnostics: Option<DebugDiagnosticsViewModel>,
    home_icon_assets: Option<RuntimeAsciiAssets>,
    pub(crate) current_user: Option<String>,
    pub(crate) current_time: Option<String>,
    entries: Vec<ShellEntry>,
    selected_entry_index: usize,
    viewport_offset: usize,
    pub(crate) title: String,
    pub(crate) labels: tundra_sdk::grid::ShortcutLabels,
    pub(crate) can_organize: bool,
    pub editing: bool,
    pub edit_selected: bool,
    pub drop_target: Option<crate::components::GridDropTarget>,
}

impl PartialEq for HomeViewModel {
    fn eq(&self, other: &Self) -> bool {
        self.display_mode == other.display_mode
            && self.diagnostics == other.diagnostics
            && self.current_user == other.current_user
            && self.current_time == other.current_time
            && self.entries == other.entries
            && self.selected_entry_index == other.selected_entry_index
            && self.viewport_offset == other.viewport_offset
            && self.title == other.title
            && self.labels == other.labels
            && self.can_organize == other.can_organize
            && self.editing == other.editing
            && self.edit_selected == other.edit_selected
            && self.drop_target == other.drop_target
    }
}

impl Eq for HomeViewModel {}

impl HomeViewModel {
    pub fn debug(diagnostics: DebugDiagnosticsViewModel) -> Self {
        Self {
            display_mode: HomeDisplayMode::Debug,
            diagnostics: Some(diagnostics),
            home_icon_assets: None,
            current_user: None,
            current_time: None,
            entries: Vec::new(),
            selected_entry_index: 0,
            viewport_offset: 0,
            title: String::new(),
            labels: Default::default(),
            can_organize: false,
            editing: false,
            edit_selected: false,
            drop_target: None,
        }
    }

    pub fn user(
        current_user: impl Into<String>,
        current_time: impl Into<String>,
        entries: Vec<ShellEntry>,
    ) -> Self {
        Self::user_with_selection(current_user, current_time, entries, 0)
    }

    pub fn user_with_selection(
        current_user: impl Into<String>,
        current_time: impl Into<String>,
        entries: Vec<ShellEntry>,
        selected_entry_index: usize,
    ) -> Self {
        Self::try_user_with_selection(current_user, current_time, entries, selected_entry_index)
            .expect("default ASCII home icon assets must load")
    }

    pub fn try_user(
        current_user: impl Into<String>,
        current_time: impl Into<String>,
        entries: Vec<ShellEntry>,
    ) -> Result<Self, AssetError> {
        Self::try_user_with_selection(current_user, current_time, entries, 0)
    }

    pub fn try_user_with_selection(
        current_user: impl Into<String>,
        current_time: impl Into<String>,
        entries: Vec<ShellEntry>,
        selected_entry_index: usize,
    ) -> Result<Self, AssetError> {
        let home_icon_assets = RuntimeAsciiAssets::load_default()?;
        Ok(Self::user_with_selection_and_icon_assets(
            current_user,
            current_time,
            entries,
            selected_entry_index,
            home_icon_assets,
        ))
    }

    pub fn user_with_icon_assets(
        current_user: impl Into<String>,
        current_time: impl Into<String>,
        entries: Vec<ShellEntry>,
        home_icon_assets: RuntimeAsciiAssets,
    ) -> Self {
        Self::user_with_selection_and_icon_assets(
            current_user,
            current_time,
            entries,
            0,
            home_icon_assets,
        )
    }

    pub fn user_with_selection_and_icon_assets(
        current_user: impl Into<String>,
        current_time: impl Into<String>,
        entries: Vec<ShellEntry>,
        selected_entry_index: usize,
        home_icon_assets: RuntimeAsciiAssets,
    ) -> Self {
        let selected_entry_index = if entries.is_empty() {
            0
        } else {
            selected_entry_index.min(entries.len() - 1)
        };

        Self {
            display_mode: HomeDisplayMode::User,
            diagnostics: None,
            home_icon_assets: Some(home_icon_assets),
            current_user: Some(current_user.into()),
            current_time: Some(current_time.into()),
            entries,
            selected_entry_index,
            viewport_offset: 0,
            title: String::new(),
            labels: Default::default(),
            can_organize: true,
            editing: false,
            edit_selected: false,
            drop_target: None,
        }
    }

    pub fn with_labels(
        mut self,
        title: String,
        labels: tundra_sdk::grid::ShortcutLabels,
        can_organize: bool,
    ) -> Self {
        self.title = title;
        self.labels = labels;
        self.can_organize = can_organize;
        self
    }

    /// Enables Debug presentation while preserving the normal Home content.
    pub fn with_debug_diagnostics(mut self, diagnostics: DebugDiagnosticsViewModel) -> Self {
        self.display_mode = HomeDisplayMode::Debug;
        self.diagnostics = Some(diagnostics);
        self
    }

    pub fn display_mode(&self) -> HomeDisplayMode {
        self.display_mode
    }

    pub fn diagnostics(&self) -> Option<&DebugDiagnosticsViewModel> {
        self.diagnostics.as_ref()
    }

    pub fn entries(&self) -> &[ShellEntry] {
        &self.entries
    }

    pub fn home_icon_for_label(&self, label: &str) -> Option<&AppIcon> {
        self.home_icon_assets
            .as_ref()
            .and_then(|assets| assets.app_icon_for_label(label))
    }

    pub fn home_icon_image_path_for_label(&self, label: &str) -> Option<PathBuf> {
        let assets = self.home_icon_assets.as_ref()?;
        let icon = assets.app_icon_for_label(label)?;
        assets.app_icon_image_path(icon.key())
    }

    pub fn home_icon_image_bytes_for_label(&self, label: &str) -> Option<&[u8]> {
        let assets = self.home_icon_assets.as_ref()?;
        let icon = assets.app_icon_for_label(label)?;
        assets.app_icon_image_bytes(icon.key())
    }

    pub fn selected_entry_index(&self) -> usize {
        self.selected_entry_index
    }

    pub fn with_viewport_offset(mut self, offset: usize) -> Self {
        self.viewport_offset = offset;
        self
    }

    pub fn viewport_offset(&self) -> usize {
        self.viewport_offset
    }
}
