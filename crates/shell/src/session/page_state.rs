//! UI data belongs to a page instance, even while another page covers it.
use super::*;
use session_core::PageInstances;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CommonPageState {
    pub(super) first_run_guide: bool,
    pub(super) workspace_draft: u64,
    pub(super) notification_message_scroll: usize,
    pub(super) overlay_manager: ShellOverlayManager,
    pub(super) table_sorts: std::collections::BTreeMap<String, ui::TableSort>,
    pub(super) page_touch: PageTouchState,
    pub(super) focused_component: ShellComponent,
    pub(super) active_popup: Option<ShellPopup>,
    pub(super) error_message: Option<i18n::LocalizedText>,
}
impl Default for CommonPageState {
    fn default() -> Self {
        Self {
            first_run_guide: false,
            workspace_draft: 0,
            notification_message_scroll: 0,
            overlay_manager: ShellOverlayManager::default(),
            table_sorts: Default::default(),
            page_touch: PageTouchState::default(),
            focused_component: ShellComponent::Home,
            active_popup: None,
            error_message: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct HomePageState {
    pub(super) app: Option<tundra_sdk::Instance<tundra_sdk::grid::GridTemplate>>,
    pub(super) revision: u64,
    pub(super) order_user_id: Option<String>,
    pub(super) context_menu: Option<(String, ui::components::ContextMenu)>,
    pub(super) drag: Option<HomeDragState>,
    pub(super) selected_home_entry_index: usize,
    pub(super) home_viewport_offset: usize,
}
impl HomePageState {
    pub(super) fn editing(&self) -> bool {
        use tundra_sdk::App;
        self.app.as_ref().is_some_and(|app| app.page().organizing)
    }
}

impl Default for HomePageState {
    fn default() -> Self {
        Self {
            app: None,
            revision: 0,
            order_user_id: None,
            context_menu: None,
            drag: None,
            selected_home_entry_index: 0,
            home_viewport_offset: 0,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct BrowserFeedback {
    pub(super) error: Option<String>,
    pub(super) pending: Vec<(String, bool)>,
}

impl BrowserFeedback {
    pub(super) fn notice(&mut self, text: String, error: bool) {
        self.error = error.then(|| text.clone());
        self.pending.push((text, error));
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct BrowserPageState {
    pub(super) app: Option<tundra_sdk::Instance<tundra_sdk::web::WebTemplate>>,
    pub(super) view: ui::browser::BrowserView,
    pub(super) feedback: BrowserFeedback,
    pub(super) commands: VecDeque<browser_runtime::Command>,
    pub(super) job: Option<tundra_sdk::web::Job>,
    pub(super) settings_actions: VecDeque<tundra_sdk::web::Request>,
    pub(super) dirty: bool,
    pub(super) picker: Option<(u64, ui::browser::Panel)>,
    pub(super) links: VecDeque<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ClockPageState {
    pub(super) clock_app: Option<tundra_sdk::Instance<tundra_sdk::clock::ClockTemplate>>,
    pub(super) clock_entry_window_start: usize,
    pub(super) clock_create_state: Option<ClockCreateState>,
}
impl Default for ClockPageState {
    fn default() -> Self {
        Self {
            clock_app: None,
            clock_entry_window_start: 0,
            clock_create_state: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SetupPageState {
    app: std::sync::OnceLock<tundra_sdk::Instance<tundra_sdk::wizard::WizardTemplate>>,
    pub(super) setup_focused_field: ui::SetupField,
    pub(super) setup_timezone_window_start: usize,
    pub(super) setup_theme_window_start: usize,
}
impl Default for SetupPageState {
    fn default() -> Self {
        Self {
            app: Default::default(),
            setup_focused_field: ui::SetupField::Language,
            setup_timezone_window_start: 0,
            setup_theme_window_start: 0,
        }
    }
}

impl SetupPageState {
    pub(super) fn model(&self) -> tundra_sdk::wizard::Page<'_> {
        use tundra_sdk::App;
        self.app
            .get_or_init(|| {
                let mut app = crate::process_host::registry::setup();
                app.start(Default::default());
                app
            })
            .page()
    }

    pub(super) fn update(
        &mut self,
        event: tundra_sdk::wizard::Event,
    ) -> Vec<tundra_sdk::wizard::Effect> {
        use tundra_sdk::App;
        if self.app.get().is_none() {
            self.model();
        }
        self.app
            .get_mut()
            .expect("initialized wizard")
            .update(event)
    }

    #[cfg(test)]
    pub(super) fn set_step(&mut self, step: ui::SetupStep) {
        use tundra_sdk::wizard::Event;
        let draft = self.model().draft;
        self.update(Event::Initialize(draft));
        for _ in 0..step.index() {
            self.update(Event::Choose {
                field: ui::SetupField::Next,
                index: 0,
            });
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct SettingsPageState {
    app: std::sync::OnceLock<tundra_sdk::Instance<tundra_sdk::settings::SettingsTemplate>>,
    pub(super) settings_state: Option<SettingsState>,
    pub(super) profile_draft_revision: Option<u64>,
}

impl SettingsPageState {
    pub(super) fn model(&self) -> tundra_sdk::settings::Page<'_> {
        use tundra_sdk::App;
        self.app
            .get_or_init(|| {
                let mut app = crate::process_host::registry::settings();
                app.start(Default::default());
                app.update(tundra_sdk::settings::Event::Register(
                    crate::process_host::registry::preferences().collect(),
                ));
                app
            })
            .page()
    }

    pub(super) fn update(
        &mut self,
        event: tundra_sdk::settings::Event,
    ) -> Vec<tundra_sdk::settings::Effect> {
        use tundra_sdk::App;
        if self.app.get().is_none() {
            self.model();
        }
        self.app
            .get_mut()
            .expect("initialized settings")
            .update(event)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SystemStatusPageState {
    pub(super) dashboard_app:
        std::sync::OnceLock<tundra_sdk::Instance<tundra_sdk::dashboard::DashboardTemplate>>,
    pub(super) system_status_route: ui::SystemStatusRoute,
    pub(super) system_status_tab: ui::SystemStatusTab,
    pub(super) system_status_selected_widget: Option<storage::SystemStatusWidgetKind>,
    pub(super) system_status_dashboard_focus: ui::SystemStatusDashboardFocus,
    pub(super) system_status_dashboard_scroll_row: u16,
    pub(super) system_status_dashboard_draft: Option<storage::SystemStatusDashboardConfig>,
    pub(super) system_status_picker_window_start: Option<usize>,
    pub(super) system_status_add_picker: Option<SystemStatusAddPickerState>,
    pub(super) system_status_size_picker: Option<SystemStatusSizePickerState>,
    pub(super) system_status_discard_dialog: bool,
    pub(super) system_status_discard_confirm_selected: bool,
    pub(super) system_status_widget_drag: Option<SystemStatusWidgetDragState>,
    pub(super) system_status_process_sort: ui::SystemStatusProcessSort,
    pub(super) system_status_selected_row: usize,
    pub(super) system_status_scroll_offset: usize,
}
impl Default for SystemStatusPageState {
    fn default() -> Self {
        Self {
            dashboard_app: Default::default(),
            system_status_route: ui::SystemStatusRoute::Dashboard,
            system_status_tab: ui::SystemStatusTab::Overview,
            system_status_selected_widget: None,
            system_status_dashboard_focus: ui::SystemStatusDashboardFocus::default(),
            system_status_dashboard_scroll_row: 0,
            system_status_dashboard_draft: None,
            system_status_picker_window_start: None,
            system_status_add_picker: None,
            system_status_size_picker: None,
            system_status_discard_dialog: false,
            system_status_discard_confirm_selected: true,
            system_status_widget_drag: None,
            system_status_process_sort: ui::SystemStatusProcessSort::default(),
            system_status_selected_row: 0,
            system_status_scroll_offset: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LauncherRunSettingsState {
    pub(super) custom: bool,
    pub(super) wait_for_enter: bool,
    pub(super) name: ui::components::TextInput,
    pub(super) id: String,
    pub(super) embedded: bool,
    pub(super) arguments: ui::components::TextInput,
    pub(super) directory: ui::components::TextInput,
    pub(super) selected: usize,
    pub(super) error: Option<i18n::LocalizedText>,
    pub(super) field_scroll: Option<usize>,
    pub(super) message_scroll: u16,
    pub(super) interaction: ui::components::FormInteraction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LauncherContextMenuState {
    pub(super) id: Option<String>,
    pub(super) menu: ui::LauncherContextMenu,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LauncherPageState {
    pub(super) search: ui::components::TextInput,
    pub(super) context_menu: Option<LauncherContextMenuState>,
    pub(super) entry_editor: Option<ui::LauncherEntryEditor>,
    pub(super) app: Option<tundra_sdk::Instance<tundra_sdk::grid::GridTemplate>>,
    pub(super) order: Vec<String>,
    pub(super) home_revision: u64,
    pub(super) launcher_selected_index: usize,
    pub(super) launcher_view_mode: launch_service::LauncherViewMode,
    pub(super) launcher_viewport_offset: usize,
    pub(super) launcher_confirm_selected: bool,
    pub(super) launcher_pending_confirmation: Option<LauncherPendingConfirmation>,
    pub(super) launcher_drag: Option<LauncherDragState>,
    pub(super) launcher_refresh_request: Option<u64>,
    pub(super) launcher_run_settings: Option<LauncherRunSettingsState>,
}
impl LauncherPageState {
    pub(super) fn organizing(&self) -> bool {
        use tundra_sdk::App;
        self.app.as_ref().is_some_and(|app| app.page().organizing)
    }
}

impl Default for LauncherPageState {
    fn default() -> Self {
        let mut search =
            ui::components::TextInput::new("launcher.search").with_horizontal_scroll(true);
        search.set_focused(true);
        Self {
            search,
            context_menu: None,
            entry_editor: None,
            app: None,
            order: Vec::new(),
            home_revision: 0,
            launcher_selected_index: 0,
            launcher_view_mode: launch_service::LauncherViewMode::LargeIcons,
            launcher_viewport_offset: 0,
            launcher_confirm_selected: true,
            launcher_pending_confirmation: None,
            launcher_drag: None,
            launcher_refresh_request: None,
            launcher_run_settings: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CommandLinePageState {
    pub(super) command_line_start_directory: Option<PathBuf>,
    pub(super) command_line_external: Option<ExternalTerminalLaunch>,
}
impl Default for CommandLinePageState {
    fn default() -> Self {
        Self {
            command_line_start_directory: None,
            command_line_external: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ExplorerPageState {
    application: std::sync::OnceLock<tundra_sdk::Instance<tundra_sdk::files::FileTemplate>>,
    pub(super) search_task: platform::task_events::Latest<file_service::ExplorerSearchResults>,
    pub(super) search_request: Option<(file_service::ExplorerSearchRequest, identity::AuthSession)>,
    pub(super) explorer_focus: ui::ExplorerFocus,
    pub(super) explorer_location_focus: Option<String>,
    pub(super) archive_dialog: Option<super::controller::ExplorerArchiveDialog>,
    pub(super) explorer_input_mode: ExplorerInputMode,
    pub(super) explorer_input: String,
    pub(super) explorer_address_cursor: usize,
    pub(super) explorer_address_selection_anchor: Option<usize>,
    pub(super) explorer_input_replace_all: bool,
    pub(super) explorer_overlay_mode: Option<ExplorerOverlayMode>,
    pub(super) explorer_overlay_selection: usize,
    pub(super) explorer_conflict_apply_to_remaining: bool,
    pub(super) explorer_purpose: ExplorerPurpose,
    pub(super) editor_picker_owner: Option<PageInstanceId>,
    pub(super) editor_picker_save_submitted: bool,
    pub(super) explorer_locations_scroll: Option<usize>,
}
impl ExplorerPageState {
    pub(super) fn application(&self) -> &tundra_sdk::Instance<tundra_sdk::files::FileTemplate> {
        use tundra_sdk::App;
        self.application.get_or_init(|| {
            let mut application = crate::process_host::registry::explorer();
            application.start(tundra_sdk::Launch::default());
            application
        })
    }

    pub(super) fn application_mut(
        &mut self,
    ) -> &mut tundra_sdk::Instance<tundra_sdk::files::FileTemplate> {
        self.application();
        self.application.get_mut().expect("initialized explorer")
    }
}
impl Default for ExplorerPageState {
    fn default() -> Self {
        Self {
            application: Default::default(),
            search_task: Default::default(),
            search_request: None,
            explorer_focus: ui::ExplorerFocus::Files,
            explorer_location_focus: None,
            archive_dialog: None,
            explorer_input_mode: ExplorerInputMode::Browse,
            explorer_input: String::new(),
            explorer_address_cursor: 0,
            explorer_address_selection_anchor: None,
            explorer_input_replace_all: false,
            explorer_overlay_mode: None,
            explorer_overlay_selection: 0,
            explorer_conflict_apply_to_remaining: false,
            explorer_purpose: ExplorerPurpose::Browse,
            editor_picker_owner: None,
            editor_picker_save_submitted: false,
            explorer_locations_scroll: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EditorPageState {
    pub(super) editor_pdf: Option<super::controller::EditorPdfPreview>,
    pub(super) editor_video: Option<super::controller::EditorVideoPreview>,
    pub(super) editor_picture_zoom: Option<ui::EditorPreviewZoom>,
    pub(super) script: super::controller::script::ScriptPageState,
    pub(super) editor_selected_menu: ui::EditorMenu,
    pub(super) editor_menu_index: usize,
    pub(super) editor_indent_tabs: bool,
    pub(super) editor_indent_width: usize,
    pub(super) editor_language: Option<String>,
    pub(super) editor_exit_group: bool,
    pub(super) editor_search_bar: Option<ui::EditorSearchBar>,
    pub(super) editor_search_memory: Option<ui::EditorSearchBar>,
    pub(super) editor_inline_replace_request: Option<(u64, u64)>,
    pub(super) editor_load_state: Option<EditorLoadState>,
    pub(super) editor_save_state: Option<EditorSaveState>,
    pub(super) editor_vim_save_result: Option<Result<PathBuf, String>>,
    pub(super) editor_vim_write_pending: bool,
    pub(super) editor_vim_expected: Option<Option<DocumentFingerprint>>,
    pub(super) editor_document_generation: u64,
    pub(super) editor_rich_render_cache: Option<EditorRichRenderCache>,
    pub(super) editor_markdown_reading: super::controller::EditorMarkdownReadingJob,
    pub(super) editor_office_graphics: super::controller::EditorOfficeGraphics,
    pub(super) editor_read_only_layout: super::controller::EditorReadOnlyLayoutJob,
    pub(super) editor_cursor_acceleration: Option<EditorCursorAccelerationState>,
    pub(super) editor_settings_dialog: Option<EditorSettingsDialogState>,
    pub(super) editor_focus: ui::EditorFocus,
    pub(super) editor_open_menu: Option<ui::EditorMenu>,
    pub(super) editor_selected_toolbar_action: Option<ui::EditorToolbarAction>,
    pub(super) editor_quick_menu_anchor: Option<CellPosition>,
    pub(super) editor_context_menu_anchor: Option<CellPosition>,
    pub(super) editor_drag_anchor: Option<document_engine::EditorPosition>,
    pub(super) editor_table_column_widths: std::collections::BTreeMap<ui::NodeId, Vec<usize>>,
    pub(super) editor_table_resize: Option<EditorTableResizeState>,
    pub(super) editor_fingerprint: Option<DocumentFingerprint>,
    pub(super) document: Option<tundra_sdk::Instance<tundra_sdk::document::DocumentTemplate>>,
    pub(super) editor_recovery_dirty_since: Option<Instant>,
    pub(super) editor_last_recovery_write: Option<Instant>,
    pub(super) editor_recovery_retry_after: Option<Instant>,
    pub(super) editor_read_session: Option<EditorReadSession>,
    pub(super) editor_config: ConfigEditorState,
    pub(super) editor_soft_wrap: bool,
    pub(super) editor_search_fields: Vec<platform::management::ManagementField>,
    pub(super) editor_preview_task: document_engine::search::PreviewTask,
    pub(super) editor_preview_request:
        Option<(u64, u64, Vec<platform::management::ManagementField>)>,
    pub(super) editor_replace_preview:
        Option<(u64, u64, Vec<document_engine::search::Replacement>)>,
    pub(super) editor_recovery_id: document_engine::recovery::RecoveryId,
    pub(super) editor_recovery_lease: Option<document_engine::recovery::EditorRecoveryLease>,
}
impl Default for EditorPageState {
    fn default() -> Self {
        Self {
            editor_pdf: None,
            editor_video: None,
            editor_picture_zoom: None,
            script: Default::default(),
            editor_selected_menu: ui::EditorMenu::File,
            editor_menu_index: 0,
            editor_indent_tabs: false,
            editor_indent_width: 4,
            editor_language: None,
            editor_exit_group: false,
            editor_search_bar: None,
            editor_search_memory: None,
            editor_inline_replace_request: None,
            editor_load_state: None,
            editor_save_state: None,
            editor_vim_save_result: None,
            editor_vim_write_pending: false,
            editor_vim_expected: None,
            editor_document_generation: 0,
            editor_rich_render_cache: None,
            editor_markdown_reading: Default::default(),
            editor_office_graphics: Default::default(),
            editor_read_only_layout: Default::default(),
            editor_cursor_acceleration: None,
            editor_settings_dialog: None,
            editor_focus: ui::EditorFocus::Canvas,
            editor_open_menu: None,
            editor_selected_toolbar_action: None,
            editor_quick_menu_anchor: None,
            editor_context_menu_anchor: None,
            editor_drag_anchor: None,
            editor_table_column_widths: std::collections::BTreeMap::new(),
            editor_table_resize: None,
            editor_fingerprint: None,
            document: None,
            editor_recovery_dirty_since: None,
            editor_last_recovery_write: None,
            editor_recovery_retry_after: None,
            editor_read_session: None,
            editor_config: ConfigEditorState::default(),
            editor_soft_wrap: false,
            editor_search_fields: Vec::new(),
            editor_replace_preview: None,
            editor_preview_task: Default::default(),
            editor_preview_request: None,
            editor_recovery_id: Default::default(),
            editor_recovery_lease: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DiagnosticsPageState {
    pub(super) diagnostics_tab: ui::DiagnosticsTab,
    pub(super) diagnostics_selected_check: usize,
    pub(super) diagnostics_selected_log: usize,
    pub(super) diagnostics_selected_incident: usize,
    pub(super) diagnostics_list_window_start: usize,
    pub(super) diagnostics_list_window_is_explicit: bool,
    pub(super) diagnostics_scanning: bool,
    pub(super) diagnostics_rescan_pending: bool,
    pub(super) diagnostics_repair_preview: Vec<diagnostic_service::DiagnosticsRepairAction>,
    pub(super) diagnostics_repair_selected: usize,
    pub(super) diagnostics_repair_log_context: Option<runtime_log::LogContext>,
    pub(super) diagnostics_repair_scroll_offset: usize,
    pub(super) diagnostics_repair_confirm_selected: bool,
    pub(super) repair_progress: Option<i18n::LocalizedText>,
    pub(super) diagnostics_detail_scroll: usize,
    pub(super) diagnostics_detail_drag: Option<u16>,
}
impl Default for DiagnosticsPageState {
    fn default() -> Self {
        Self {
            diagnostics_tab: ui::DiagnosticsTab::Health,
            diagnostics_selected_check: 0,
            diagnostics_selected_log: 0,
            diagnostics_selected_incident: 0,
            diagnostics_list_window_start: 0,
            diagnostics_list_window_is_explicit: false,
            diagnostics_scanning: false,
            diagnostics_rescan_pending: false,
            diagnostics_repair_preview: Vec::new(),
            diagnostics_repair_selected: 0,
            diagnostics_repair_log_context: None,
            diagnostics_repair_scroll_offset: 0,
            diagnostics_repair_confirm_selected: true,
            repair_progress: None,
            diagnostics_detail_scroll: 0,
            diagnostics_detail_drag: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LogsPageState {
    pub(super) logs_app: std::sync::OnceLock<tundra_sdk::Instance<tundra_sdk::logs::LogTemplate>>,
    pub(super) logs_state: LogsUiState,
}
impl Default for LogsPageState {
    fn default() -> Self {
        Self {
            logs_app: Default::default(),
            logs_state: LogsUiState::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ManagementPageState {
    pub(super) management_state: ManagementState,
}
impl Default for ManagementPageState {
    fn default() -> Self {
        Self {
            management_state: ManagementState::default(),
        }
    }
}

// A binding owns its controls and may use a document or directory model.
// Background delivery selects the same bindings as the foreground page.
macro_rules! template_bindings {
    ($($field:ident: $state:ty => $($screen:ident)|+ $(, $model:ident)?;)+) => {
        #[derive(Debug, Clone, Default, PartialEq, Eq)]
        pub(super) struct TemplateBindings {
            pub(super) screens: BTreeMap<PageInstanceId, ShellScreen>,
            pub(super) common: PageInstances<CommonPageState>,
            $(pub(super) $field: PageInstances<$state>,)+
        }

        #[derive(Clone, Copy)]
        pub(super) struct Selection {
            common: Option<PageInstanceId>,
            $($field: Option<PageInstanceId>,)+
        }

        impl TemplateBindings {
            pub(super) fn remove(&mut self, id: PageInstanceId) {
                self.screens.remove(&id);
                self.common.remove(id);
                $(self.$field.remove(id);)+
            }

            pub(super) fn selection(&self) -> Selection {
                Selection {
                    common: self.common.selected_id(),
                    $($field: self.$field.selected_id(),)+
                }
            }

            pub(super) fn nearest(&self, path: impl DoubleEndedIterator<Item=PageInstanceId> + Clone) -> Selection {
                Selection {
                    common: path.clone().next_back(),
                    $($field: path.clone().rev().find(|&id| self.$field.get(id).is_some()),)+
                }
            }
        }

        impl ShellSession {
            pub(super) fn bind_page(&mut self, id: PageInstanceId, screen: ShellScreen) {
                use ShellScreen::*;
                let pages = &mut self.ui.pages;
                pages.screens.insert(id, screen);
                pages.common.create(id);
                pages.common.select(Some(id));
                pages.common.focused_component = super::navigation::screen_focus(screen);
                self.app.select_notification_page(id);
                // An ordinary host only uses Home as the return point for window close.
                if (screen == Home && !self.owns_home())
                    || (screen == FirstRunSetup && self.ui.window_owner == window_launch::WindowOwner::Shell)
                {
                    return;
                }
                $(
                    if matches!(screen, $(ShellScreen::$screen)|+) {
                        self.ui.pages.$field.create(id);
                        self.ui.pages.$field.select(Some(id));
                        $(self.app.register_page(id, crate::host_state::ServiceKind::$model);)?
                    }
                )+
            }

            pub(super) fn select_owner(&mut self, id: PageInstanceId) {
                let pages = &mut self.ui.pages;
                pages.common.select(Some(id));
                $(
                    if pages.$field.get(id).is_some() {
                        pages.$field.select(Some(id));
                        $(self.app.select_page(Some(id), crate::host_state::ServiceKind::$model);)?
                    }
                )+
            }

            pub(super) fn restore_bindings(&mut self, selected: Selection) {
                let pages = &mut self.ui.pages;
                pages.common.select(selected.common.filter(|id| pages.common.get(*id).is_some()));
                $(
                    pages.$field.select(selected.$field.filter(|id| pages.$field.get(*id).is_some()));
                    $(self.app.select_page(pages.$field.selected_id(), crate::host_state::ServiceKind::$model);)?
                )+
            }
        }
    };
}

template_bindings! {
    home: HomePageState => Home;
    setup: SetupPageState => FirstRunSetup;
    launcher: LauncherPageState => Launcher, Launcher;
    browser: BrowserPageState => Browser;
    clock: ClockPageState => Clock;
    settings: SettingsPageState => Settings;
    system_status: SystemStatusPageState => SystemStatus;
    command_line: CommandLinePageState => CommandLine;
    explorer: ExplorerPageState => Explorer, Explorer;
    editor: EditorPageState => Editor, Editor;
    diagnostics: DiagnosticsPageState => Diagnostics | SystemStatus, Diagnostics;
    logs: LogsPageState => Logs | Editor;
    management: ManagementPageState => Management | Editor;
}

impl ShellSession {
    // Closing a window must not initialize unrelated Apps or revive a removed page.
    pub(super) fn page_app_close(&mut self, id: PageInstanceId) -> Option<tundra_sdk::Close> {
        use ShellScreen::*;
        use tundra_sdk::App;

        let pages = &mut self.pages;
        Some(match *pages.screens.get(&id)? {
            FirstRunSetup => pages.setup.get_mut(id)?.app.get_mut()?.request_close(),
            Home => pages.home.get_mut(id)?.app.as_mut()?.request_close(),
            Launcher => pages.launcher.get_mut(id)?.app.as_mut()?.request_close(),
            Browser => pages.browser.get_mut(id)?.app.as_mut()?.request_close(),
            Clock => pages.clock.get_mut(id)?.clock_app.as_mut()?.request_close(),
            Logs => pages.logs.get_mut(id)?.logs_app.get_mut()?.request_close(),
            Settings => pages.settings.get_mut(id)?.app.get_mut()?.request_close(),
            SystemStatus => pages
                .system_status
                .get_mut(id)?
                .dashboard_app
                .get_mut()?
                .request_close(),
            Management => pages
                .management
                .get_mut(id)?
                .management_state
                .request_close(),
            Explorer => {
                return self.with_page_context(id, |state| {
                    let listing = state.file_listing(state.app.explorer_state()?);
                    // A cancelled close must preserve the current picker and its draft.
                    let mut app = state.pages.explorer.application.get()?.clone();
                    app.update(tundra_sdk::files::Event::Listing(listing));
                    Some(app.request_close())
                })?;
            }
            // Documents require revision checks. Terminal Apps belong to their PTY hosts.
            Editor | CommandLine | Diagnostics | ExitConfirm => return None,
        })
    }
}
