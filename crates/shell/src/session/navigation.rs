use super::*;
use workspace_protocol::BackAction;

#[derive(Debug, Clone, PartialEq, Eq)]
struct NavigationEntry {
    id: PageInstanceId,
    focus: ShellComponent,
    opening_button: Option<(Rect, (u16, u16))>,
}

/// Owns the actual opening path. Only this module can change its private storage.
/// `path` remains separate so the public read-only screen_stack() API can borrow it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ShellNavigation {
    path: Vec<ShellScreen>,
    entries: Vec<NavigationEntry>,
    restored_checkpoints: HashSet<u64>,
    parked: HashMap<PageInstanceId, NavigationEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct NavigationCheckpoint {
    before: ShellNavigation,
    after: Vec<PageInstanceId>,
    operation: u64,
}

impl NavigationCheckpoint {
    pub(in crate::session) fn origin_page_id(&self) -> PageInstanceId {
        self.before.entries.last().expect("navigation root").id
    }
}

pub(super) fn screen_focus(screen: ShellScreen) -> ShellComponent {
    match screen {
        ShellScreen::FirstRunSetup => ShellComponent::Wizard("Wizard"),
        ShellScreen::Home => ShellComponent::Home,
        ShellScreen::Browser => ShellComponent::Browser,
        ShellScreen::Clock => ShellComponent::ClockNewButton,
        ShellScreen::Diagnostics => ShellComponent::Diagnostics,
        ShellScreen::Logs => ShellComponent::Logs,
        ShellScreen::Management => ShellComponent::Management,
        ShellScreen::SystemStatus => ShellComponent::SystemStatus,
        ShellScreen::Explorer => ShellComponent::Explorer,
        ShellScreen::Launcher => ShellComponent::Launcher,
        ShellScreen::CommandLine => ShellComponent::CommandLine,
        ShellScreen::Editor => ShellComponent::Editor,
        ShellScreen::Settings => ShellComponent::Settings,
        ShellScreen::ExitConfirm => ShellComponent::ExitDialog,
    }
}

impl ShellNavigation {
    pub(super) fn new(root: ShellScreen) -> Self {
        let mut navigation = Self {
            path: Vec::new(),
            entries: Vec::new(),
            restored_checkpoints: HashSet::new(),
            parked: HashMap::new(),
        };
        navigation.push(root);
        navigation
    }

    pub(super) fn path(&self) -> &[ShellScreen] {
        &self.path
    }

    fn push(&mut self, screen: ShellScreen) {
        self.path.push(screen);
        self.entries.push(NavigationEntry {
            id: PageInstanceId::new(),
            focus: screen_focus(screen),
            opening_button: None,
        });
    }

    fn remember_focus(&mut self, focus: ShellComponent) {
        if let Some(entry) = self.entries.last_mut() {
            entry.focus = focus;
        }
    }

    fn leave(&mut self, screen: ShellScreen) -> Option<ShellComponent> {
        if self.path.last() != Some(&screen) {
            return None;
        }
        self.path.pop();
        self.entries.pop();
        if self.path.is_empty() {
            self.push(ShellScreen::Home);
        }
        self.entries.last().map(|entry| entry.focus)
    }

    fn reset(&mut self, root: ShellScreen) {
        self.parked.clear();
        self.path.clear();
        self.entries.clear();
        self.push(root);
    }

    fn restore(&mut self, checkpoint: &NavigationCheckpoint) -> Option<ShellComponent> {
        // Each load may restore its saved path only once.
        if self.restored_checkpoints.contains(&checkpoint.operation) {
            return None;
        }
        // A late failure must not replace a page the user has since closed/reopened.
        if !self
            .entries
            .iter()
            .map(|entry| entry.id)
            .take(checkpoint.after.len())
            .eq(checkpoint.after.iter().copied())
        {
            return None;
        }
        self.restored_checkpoints.insert(checkpoint.operation);
        let tail_path = self.path.split_off(checkpoint.after.len());
        let tail_entries = self.entries.split_off(checkpoint.after.len());
        self.path = checkpoint.before.path.clone();
        self.entries = checkpoint.before.entries.clone();
        self.path.extend(tail_path);
        self.entries.extend(tail_entries);
        self.entries.last().map(|entry| entry.focus)
    }
}

impl ShellSession {
    pub(in crate::session) fn activate_task_page(&mut self, id: PageInstanceId) -> bool {
        if self.page_screen(id).is_none() {
            return false;
        }
        if self.navigation.parked.contains_key(&id) {
            self.restore_script_page(id);
            return true;
        }
        let Some(index) = self
            .navigation
            .entries
            .iter()
            .position(|entry| entry.id == id)
        else {
            return false;
        };
        if index + 1 == self.navigation.entries.len() {
            return true;
        }
        self.cancel_pointer_gestures_for_modal();
        let screen = self.navigation.path.remove(index);
        let entry = self.navigation.entries.remove(index);
        self.navigation.path.push(screen);
        self.navigation.entries.push(entry);
        self.restore_navigation_page();
        self.refresh_hit_map();
        true
    }

    pub(in crate::session) fn park_script_page(&mut self, id: PageInstanceId) {
        let Some(index) = self
            .navigation
            .entries
            .iter()
            .position(|entry| entry.id == id)
        else {
            return;
        };
        if self.navigation.entries.len() == 1 {
            return;
        }
        self.cancel_pointer_gestures_for_modal();
        self.navigation.path.remove(index);
        let entry = self.navigation.entries.remove(index);
        self.navigation.parked.insert(id, entry);
        self.restore_navigation_page();
        self.refresh_hit_map();
    }

    pub(in crate::session) fn restore_script_page(&mut self, id: PageInstanceId) {
        if let Some(entry) = self.navigation.parked.remove(&id) {
            self.cancel_pointer_gestures_for_modal();
            self.navigation.path.push(ShellScreen::Editor);
            self.navigation.entries.push(entry);
            self.restore_navigation_page();
            self.refresh_hit_map();
        } else {
            self.activate_editor_document_page(id);
        }
    }

    /// Documents opened together share the same return destination. Keep their
    /// page instances (including file tasks and recovery) intact when switching.
    pub(in crate::session) fn editor_document_pages(&self) -> Vec<PageInstanceId> {
        self.navigation
            .path
            .iter()
            .zip(&self.navigation.entries)
            .rev()
            .take_while(|(screen, _)| **screen == ShellScreen::Editor)
            .map(|(_, entry)| entry.id)
            .collect()
    }

    pub(in crate::session) fn activate_editor_document_page(&mut self, id: PageInstanceId) {
        if self.content_page_id() == id || !self.editor_document_pages().contains(&id) {
            return;
        }
        if let Some(index) = self
            .navigation
            .entries
            .iter()
            .position(|entry| entry.id == id)
        {
            self.cancel_pointer_gestures_for_modal();
            let entry = self.navigation.entries.remove(index);
            self.navigation.entries.push(entry);
            self.restore_navigation_page();
            self.pages.common.focused_component = ShellComponent::Editor;
            self.refresh_hit_map();
        }
    }
    pub(in crate::session) fn initialize_root_page(&mut self) {
        let id = self.active_page_id();
        let screen = self.active_screen();
        self.bind_page(id, screen);
    }

    pub fn active_page_id(&self) -> PageInstanceId {
        self.navigation.entries.last().expect("navigation root").id
    }

    pub fn content_page_id(&self) -> PageInstanceId {
        let index = if self.active_screen() == ShellScreen::ExitConfirm
            && self.navigation.entries.len() > 1
        {
            self.navigation.entries.len() - 2
        } else {
            self.navigation.entries.len() - 1
        };
        self.navigation.entries[index].id
    }

    pub(super) fn content_opening_button(&self) -> Option<Rect> {
        self.navigation
            .entries
            .iter()
            .find(|entry| entry.id == self.content_page_id())?
            .opening_button
            .filter(|(_, size)| *size == self.terminal_size)
            .map(|(area, _)| area)
    }

    pub fn live_page_ids(&self) -> Vec<PageInstanceId> {
        self.navigation
            .entries
            .iter()
            .map(|entry| entry.id)
            .collect()
    }

    pub fn page_screen(&self, id: PageInstanceId) -> Option<ShellScreen> {
        self.pages.screens.get(&id).copied()
    }

    pub fn command_line_start_directory_for(&self, id: PageInstanceId) -> Option<&std::path::Path> {
        self.pages
            .command_line
            .get(id)?
            .command_line_start_directory
            .as_deref()
    }

    pub(in crate::session) fn enter_screen(&mut self, screen: ShellScreen) {
        if self.active_screen() == screen {
            return;
        }
        self.enter_new_page(screen);
    }

    pub(in crate::session) fn enter_new_page(&mut self, screen: ShellScreen) {
        self.cancel_pointer_gestures_for_modal();
        let focus = self.pages.common.focused_component;
        self.navigation.remember_focus(focus);
        self.navigation.push(screen);
        self.navigation.entries.last_mut().unwrap().opening_button = self
            .interaction
            .motion_origin
            .map(|area| (area, self.terminal_size));
        let id = self.active_page_id();
        self.bind_page(id, screen);
    }

    pub(in crate::session) fn reset_navigation(&mut self, root: ShellScreen) {
        self.cancel_pointer_gestures_for_modal();
        self.tasks.reset();
        self.pending_session_exit = None;
        self.pending_page_closes.clear();
        self.approved_editor_closes.clear();
        let old = self.pages.common.ids();
        for id in old {
            self.pages.remove(id);
            self.app.remove_page(id);
        }
        self.navigation.reset(root);
        self.initialize_root_page();
    }

    /// Select the nearest live instance of each kind for controller calls. An
    /// Editor remains available to its file picker without sharing another Editor.
    fn restore_navigation_page(&mut self) {
        let selection = self
            .pages
            .nearest(self.navigation.entries.iter().map(|entry| entry.id));
        self.restore_bindings(selection);
        self.app.select_notification_page(self.active_page_id());
    }

    /// Deliver a result to its owner without changing the visible navigation path.
    pub(in crate::session) fn with_page_context<R>(
        &mut self,
        id: PageInstanceId,
        action: impl FnOnce(&mut Self) -> R,
    ) -> Option<R> {
        self.page_screen(id)?;
        let selection = self.pages.selection();
        let path = self.live_page_ids();
        self.select_owner(id);
        let result = action(self);
        if path == self.live_page_ids() {
            self.restore_bindings(selection);
        } else {
            self.restore_navigation_page();
        }
        Some(result)
    }

    pub(in crate::session) fn return_from_screen(&mut self, screen: ShellScreen) {
        if self.active_screen() == screen {
            self.request_page_close(self.active_page_id());
        }
    }

    /// Close an exact instance; a late terminal exit cannot close a different page.
    pub fn close_page_instance(&mut self, id: PageInstanceId) {
        if self.page_screen(id) == Some(ShellScreen::Explorer) {
            self.remember_explorer_directory([id]);
        }
        self.tasks.remove_window_page(id);
        if self.navigation.parked.remove(&id).is_some() {
            self.tasks.close_queries(id);
            self.pages.remove(id);
            self.app.remove_page(id);
            return;
        }
        let Some(index) = self
            .navigation
            .entries
            .iter()
            .position(|entry| entry.id == id)
        else {
            return;
        };
        let was_visible = self.active_page_id() == id;
        if was_visible {
            self.cancel_pointer_gestures_for_modal();
        }
        self.navigation.path.remove(index);
        self.navigation.entries.remove(index);
        self.tasks.close_queries(id);
        self.pending_page_closes.remove(&id);
        self.approved_editor_closes.remove(&id);
        self.pages.remove(id);
        self.app.remove_page(id);
        if self.navigation.path.is_empty() {
            self.navigation.push(ShellScreen::Home);
            self.initialize_root_page();
        }
        self.restore_navigation_page();
        if !was_visible {
            return;
        }
        let message = match self.active_screen() {
            ShellScreen::Launcher => i18n::msg!("shell-launcher"),
            ShellScreen::Explorer => i18n::msg!("shell-explorer"),
            ShellScreen::Editor => i18n::msg!("shell-editor"),
            ShellScreen::Logs => i18n::msg!("shell-logs"),
            ShellScreen::Diagnostics => i18n::msg!("shell-diagnostics"),
            ShellScreen::SystemStatus => i18n::msg!("shell-system-status"),
            ShellScreen::Settings => i18n::msg!("settings-ready"),
            ShellScreen::Browser => i18n::msg!("app-browser-name"),
            ShellScreen::Clock => i18n::msg!("shell-clock"),
            _ => i18n::msg!("shell-ready"),
        };
        self.notify_status(message);
        self.refresh_hit_map();
    }

    pub(in crate::session) fn begin_editor_navigation(
        &mut self,
        from_picker: bool,
    ) -> NavigationCheckpoint {
        let focus = self.pages.common.focused_component;
        self.navigation.remember_focus(focus);
        let before = self.navigation.clone();
        if from_picker {
            if let Some(focus) = self.navigation.leave(ShellScreen::Explorer) {
                self.pages.common.focused_component = focus;
                self.restore_navigation_page();
            }
        }
        if self.active_screen() == ShellScreen::Editor && self.editor_needs_new_page() {
            self.enter_new_page(ShellScreen::Editor);
        } else {
            self.enter_screen(ShellScreen::Editor);
        }
        NavigationCheckpoint {
            operation: PageInstanceId::new().get(),
            before,
            after: self
                .navigation
                .entries
                .iter()
                .map(|entry| entry.id)
                .collect(),
        }
    }

    pub(in crate::session) fn finish_editor_load_navigation(
        &mut self,
        operation: &EditorLoadOperation,
    ) {
        if let EditorLoadOperation::Open { rollback, .. } = operation {
            let live = self.live_page_ids();
            for entry in &rollback.before.entries {
                if !live.contains(&entry.id) {
                    self.tasks.close_queries(entry.id);
                    self.pages.remove(entry.id);
                    self.app.remove_page(entry.id);
                }
            }
            self.restore_navigation_page();
        }
    }

    pub(in crate::session) fn restore_editor_load_navigation(
        &mut self,
        operation: &EditorLoadOperation,
    ) {
        if let EditorLoadOperation::Open { rollback, .. } = operation {
            // Keep a later overlay's live focus while restoring the path beneath it.
            let focus = self
                .pages
                .common
                .get(self.active_page_id())
                .expect("visible page state")
                .focused_component;
            self.navigation.remember_focus(focus);
            let previous = self.live_page_ids();
            if let Some(focus) = self.navigation.restore(rollback) {
                let live = self.live_page_ids();
                for id in previous {
                    if !live.contains(&id) {
                        self.tasks.close_queries(id);
                        self.pages.remove(id);
                        self.app.remove_page(id);
                    }
                }
                self.interaction.button_capture = None;
                self.restore_navigation_page();
                self.pages.common.focused_component = focus;
            }
        }
    }

    fn back_navigation(&self) -> Option<(BackAction, (RoutedTarget, ShellCommand))> {
        let screen = self.active_screen();
        let escape = KeyInput::new(InputKey::Escape);
        let cancel = |route| Some((BackAction::Cancel, route));
        if self.auto_admin_visible() {
            return self.auto_admin_can_go_back().then_some((
                BackAction::Cancel,
                (RoutedTarget::Global, ShellCommand::CaptureOverlayInput),
            ));
        }
        if let Some(overlay) = self.interactive_overlays().last() {
            return match overlay.component() {
                Some(ShellComponent::Explorer) => self.explorer_back(),
                Some(ShellComponent::Launcher) => self.launcher_back(),
                _ => self.route_overlay_key(&escape).and_then(|route| {
                    (!matches!(
                        route.1,
                        ShellCommand::CaptureOverlayInput | ShellCommand::Noop
                    ))
                    .then_some((BackAction::Cancel, route))
                }),
            };
        }

        let command = |command| (RoutedTarget::Global, command);
        match screen {
            ShellScreen::Explorer => {
                if let Some(back) = self.explorer_back() {
                    return Some(back);
                }
            }
            ShellScreen::Launcher => {
                if let Some(back) = self.launcher_back() {
                    return Some(back);
                }
            }
            ShellScreen::Home if self.owns_home() && self.pages.home.drag.is_some() => {
                return cancel(command(ShellCommand::HomeCancelDrag));
            }
            ShellScreen::Home if self.owns_home() && self.pages.home.editing() => {
                return cancel(command(ShellCommand::HomeEdit));
            }
            _ => {}
        }

        if self.back_cancels_pointer_gesture() {
            return cancel(command(ShellCommand::CancelPointerGesture));
        }
        let local = match screen {
            ShellScreen::Home if self.owns_home() && self.home_requests_power_menu() => {
                Some((BackAction::PowerMenu, command(ShellCommand::RequestExit)))
            }
            ShellScreen::FirstRunSetup
                if self.window_owner != window_launch::WindowOwner::Shell =>
            {
                self.to_setup_view_model().command("back").map(|event| {
                    (
                        BackAction::PreviousPage,
                        command(ShellCommand::WizardInput(ui::WizardInput::Event(event))),
                    )
                })
            }
            ShellScreen::SystemStatus => {
                let route = self.route_system_status_key(&escape);
                match route.1 {
                    ShellCommand::SystemStatusBack => Some((BackAction::PreviousPage, route)),
                    ShellCommand::SystemStatusRequestCancelEdit => {
                        Some((BackAction::Cancel, route))
                    }
                    _ => None,
                }
            }
            ShellScreen::Browser
                if self.pages.browser.view.modal()
                    || self.pages.browser.view.editing.is_some()
                    || (!self.pages.browser.view.web()
                        && self.pages.browser.view.engine.running)
                    || self.pages.browser.view.panel == ui::browser::Panel::Find =>
            {
                cancel((
                    RoutedTarget::Component(ShellComponent::Browser),
                    ShellCommand::BrowserInput(InputEvent::Key(escape.clone())),
                ))
            }
            ShellScreen::Editor => self.editor_local_back(&escape),
            ShellScreen::Management => self.management_local_back(&escape),
            ShellScreen::Logs => self.logs_local_back(&escape),
            _ => None,
        };
        if local.is_some() {
            return local;
        }
        self.parent_page_back(&escape)
    }

    fn parent_page_back(
        &self,
        escape: &KeyInput,
    ) -> Option<(BackAction, (RoutedTarget, ShellCommand))> {
        let screen = self.active_screen();
        let [.., parent, _] = self.screen_stack() else {
            return None;
        };
        if screen == ShellScreen::Launcher {
            let action = if *parent == ShellScreen::Home {
                BackAction::Home
            } else {
                BackAction::PreviousPage
            };
            return Some((action, (RoutedTarget::Global, ShellCommand::CloseLauncher)));
        }
        if matches!(parent, ShellScreen::Home | ShellScreen::Launcher) {
            return None;
        }
        let route = match screen {
            ShellScreen::Clock => self.route_clock_key(escape),
            ShellScreen::Diagnostics => self.route_diagnostics_key(escape),
            ShellScreen::SystemStatus => self.route_system_status_key(escape),
            ShellScreen::Explorer => (RoutedTarget::Global, ShellCommand::CloseExplorer),
            ShellScreen::Editor => (
                RoutedTarget::Component(ShellComponent::Editor),
                ShellCommand::EditorKey(escape.clone()),
            ),
            ShellScreen::Settings => (
                RoutedTarget::Component(ShellComponent::Settings),
                ShellCommand::SettingsKey(escape.clone()),
            ),
            ShellScreen::Logs => (
                RoutedTarget::Component(ShellComponent::Logs),
                ShellCommand::LogsKey(escape.clone()),
            ),
            ShellScreen::Management => (
                RoutedTarget::Component(ShellComponent::Management),
                ShellCommand::ManagementKey(escape.clone()),
            ),
            _ => return None,
        };
        Some((BackAction::PreviousPage, route))
    }

    fn back_cancels_pointer_gesture(&self) -> bool {
        // Explorer and Launcher decide how to cancel their own drags.
        !matches!(
            self.active_screen(),
            ShellScreen::Explorer | ShellScreen::Launcher
        ) && (self.scrollbar_drag.is_some()
            || self.touch_pages_pointer_drag_active()
            || self.pages.system_status.system_status_widget_drag.is_some()
            || self.pages.diagnostics.diagnostics_detail_drag.is_some()
            || self.pages.editor.editor_table_resize.is_some()
            || self.pages.editor.editor_drag_anchor.is_some()
            || self.pages.editor.script.drag.is_some()
            || self.management_pointer_drag_active()
            || self.logs_pointer_drag_active())
    }

    pub(super) fn back_action(&self) -> Option<BackAction> {
        self.back_navigation().map(|(action, _)| action)
    }

    pub(in crate::session) fn route_back_button(&self) -> (RoutedTarget, ShellCommand) {
        let displayed = self.frame_layout.and_then(|layout| layout.back_action);
        match self.back_navigation() {
            Some((action, route)) if Some(action) == displayed => route,
            // Launcher names the window underneath it in the workspace header.
            Some((BackAction::Home, route))
                if displayed == Some(BackAction::PreviousPage)
                    && self.active_screen() == ShellScreen::Launcher =>
            {
                route
            }
            _ => (RoutedTarget::Global, ShellCommand::Noop),
        }
    }

    pub(in crate::session) fn route_back_key(
        &self,
        key: &KeyInput,
    ) -> (RoutedTarget, ShellCommand) {
        if key.phase == InputPhase::Press && !key.has_non_shift_modifier() {
            if let Some((_, route)) = self.back_navigation() {
                return route;
            }
        }
        if self.interactive_overlays().is_empty() {
            match self.active_screen() {
                ShellScreen::CommandLine => {
                    return (
                        RoutedTarget::Component(ShellComponent::CommandLine),
                        ShellCommand::CommandLineKey(key.clone()),
                    );
                }
                ShellScreen::Browser => {
                    return (
                        RoutedTarget::Component(ShellComponent::Browser),
                        ShellCommand::BrowserInput(InputEvent::Key(key.clone())),
                    );
                }
                ShellScreen::Management if self.management_native_escape() => {
                    return (
                        RoutedTarget::Component(ShellComponent::Management),
                        ShellCommand::ManagementKey(key.clone()),
                    );
                }
                _ => {}
            }
        }
        (RoutedTarget::Global, ShellCommand::Noop)
    }

    pub(super) fn escape_cancels_action(&self, input: &InputEvent) -> bool {
        matches!(input, InputEvent::Key(key) if key.key == InputKey::Escape && !key.has_non_shift_modifier())
            && self.back_action() == Some(BackAction::Cancel)
    }

    #[cfg(test)]
    pub(in crate::session) fn set_navigation_path(&mut self, path: Vec<ShellScreen>) {
        let mut screens = path.into_iter();
        self.reset_navigation(screens.next().unwrap_or(ShellScreen::Home));
        for screen in screens {
            self.enter_screen(screen);
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/session/navigation.rs"]
mod tests;
