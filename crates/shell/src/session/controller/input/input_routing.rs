use crate::session::*;

impl ShellSession {
    pub(in crate::session) fn route_key_input(
        &self,
        key: &KeyInput,
    ) -> (RoutedTarget, ShellCommand) {
        if key.key == InputKey::Escape {
            return self.route_back_key(key);
        }
        if let Some(routed) = self.route_overlay_key(key) {
            return routed;
        }
        if self.active_screen() == ShellScreen::CommandLine {
            return (
                RoutedTarget::Component(ShellComponent::CommandLine),
                ShellCommand::CommandLineKey(key.clone()),
            );
        }

        if key.phase == InputPhase::Press
            && key.key == InputKey::F(1)
            && self.active_screen() != ShellScreen::CommandLine
        {
            return (RoutedTarget::Global, ShellCommand::OpenPageHelp);
        }

        if !key.phase.is_press_like() {
            if self.active_screen() == ShellScreen::Editor
                && matches!(
                    key.key,
                    InputKey::Left | InputKey::Right | InputKey::Up | InputKey::Down
                )
            {
                return (
                    RoutedTarget::Component(ShellComponent::Editor),
                    ShellCommand::EditorKey(key.clone()),
                );
            }
            return (RoutedTarget::Global, ShellCommand::Noop);
        }

        if key.phase == InputPhase::Press
            && key.key == InputKey::F(6)
            && key.modifiers.is_control()
            && !key.modifiers.alt
            && !key.modifiers.super_key
            && !key.modifiers.hyper
            && !key.modifiers.meta
            && let Some(column) = self.next_table_sort_column(key.modifiers.shift)
        {
            return (RoutedTarget::Global, ShellCommand::SortTable(column));
        }

        if self.active_screen() == ShellScreen::Clock {
            return self.route_clock_key(key);
        }
        if self.active_screen() == ShellScreen::Browser {
            return (
                RoutedTarget::Component(ShellComponent::Browser),
                ShellCommand::BrowserInput(InputEvent::Key(key.clone())),
            );
        }

        if self.active_screen() == ShellScreen::Logs {
            return (
                RoutedTarget::Component(ShellComponent::Logs),
                ShellCommand::LogsKey(key.clone()),
            );
        }
        if self.active_screen() == ShellScreen::Management {
            return (
                RoutedTarget::Component(ShellComponent::Management),
                ShellCommand::ManagementKey(key.clone()),
            );
        }
        if self.active_screen() == ShellScreen::Diagnostics {
            return self.route_diagnostics_key(key);
        }
        if self.active_screen() == ShellScreen::SystemStatus {
            return self.route_system_status_key(key);
        }

        if self.active_screen() == ShellScreen::FirstRunSetup {
            return self.route_setup_key(key);
        }

        if self.active_screen() == ShellScreen::Explorer {
            return self.route_explorer_key(key);
        }

        if self.active_screen() == ShellScreen::Launcher {
            return self.route_launcher_key(key);
        }

        if self.active_screen() == ShellScreen::Editor {
            return (
                RoutedTarget::Component(ShellComponent::Editor),
                ShellCommand::EditorKey(key.clone()),
            );
        }

        if self.active_screen() == ShellScreen::Settings {
            return (
                RoutedTarget::Component(ShellComponent::Settings),
                ShellCommand::SettingsKey(key.clone()),
            );
        }

        if self.active_screen() == ShellScreen::Home
            && (key.has_non_shift_modifier()
                || (key.phase != InputPhase::Press
                    && matches!(
                        key.key,
                        InputKey::Char(_) | InputKey::Enter | InputKey::Escape
                    )))
        {
            return (RoutedTarget::Global, ShellCommand::RecordInput);
        }

        if matches!(&key.key, InputKey::BackTab)
            || (matches!(&key.key, InputKey::Tab) && key.modifiers.shift)
        {
            return (RoutedTarget::Global, ShellCommand::FocusPrevious);
        }
        if matches!(&key.key, InputKey::Tab) {
            return (RoutedTarget::Global, ShellCommand::FocusNext);
        }

        let home_action = if self.active_screen() == ShellScreen::Home {
            use crate::process_host::registry::Entry;
            use tundra_sdk::help::Key;
            match key.key {
                InputKey::F(n) => Entry::Home.command(Key::function(n)),
                InputKey::Enter => Entry::Home.command(Key::Enter),
                InputKey::Char(' ') => Entry::Home.command(Key::Space),
                _ => key.shortcut().and_then(|key| Entry::Home.command(key)),
            }
        } else {
            None
        };
        match self.active_screen() {
            ShellScreen::Home
                if home_action == Some("organize") && key.phase == InputPhase::Press =>
            {
                (
                    RoutedTarget::Component(ShellComponent::Home),
                    ShellCommand::HomeEdit,
                )
            }
            ShellScreen::Home
                if self.pages.common.focused_component == ShellComponent::HomeEdit
                    && matches!(key.key, InputKey::Enter | InputKey::Char(' ')) =>
            {
                (
                    RoutedTarget::Component(ShellComponent::HomeEdit),
                    ShellCommand::HomeEdit,
                )
            }
            ShellScreen::Home if self.pages.home.editing() && home_action == Some("reorder") => (
                RoutedTarget::Component(ShellComponent::Home),
                ShellCommand::HomeMove(if key.key == InputKey::Left { -1 } else { 1 }),
            ),
            _ if self.pages.common.focused_component == ShellComponent::ClockButton
                && matches!(&key.key, InputKey::Enter | InputKey::Char(' ')) =>
            {
                (
                    RoutedTarget::Component(ShellComponent::ClockButton),
                    self.clock_button_activation_command(),
                )
            }
            _ if self.pages.common.focused_component == ShellComponent::TopBar
                && key.phase == InputPhase::Press
                && key.is_unmodified_action_key()
                && matches!(
                    key.key,
                    InputKey::Enter | InputKey::Space | InputKey::Char(' ')
                ) =>
            {
                (
                    RoutedTarget::Component(ShellComponent::TopBar),
                    ShellCommand::RequestExit,
                )
            }
            _ if self.pages.common.focused_component == ShellComponent::HelpButton
                && matches!(&key.key, InputKey::Enter | InputKey::Char(' ')) =>
            {
                (
                    RoutedTarget::Component(ShellComponent::HelpButton),
                    ShellCommand::OpenPageHelp,
                )
            }
            _ if self.pages.common.focused_component == ShellComponent::StatusBar
                && key.phase == InputPhase::Press
                && key.is_unmodified_action_key()
                && matches!(&key.key, InputKey::Enter | InputKey::Char(' ')) =>
            {
                (
                    RoutedTarget::Component(ShellComponent::StatusBar),
                    ShellCommand::Activate {
                        target: ShellComponent::StatusBar,
                        coordinates: (0, 0),
                        click: ClickKind::Single,
                    },
                )
            }
            ShellScreen::Home if matches!(&key.key, InputKey::Left) => (
                RoutedTarget::Component(ShellComponent::Home),
                ShellCommand::HomeEntryLeft,
            ),
            ShellScreen::Home if matches!(&key.key, InputKey::Right) => (
                RoutedTarget::Component(ShellComponent::Home),
                ShellCommand::HomeEntryRight,
            ),
            ShellScreen::Home if matches!(&key.key, InputKey::Up) => (
                RoutedTarget::Component(ShellComponent::Home),
                ShellCommand::HomeEntryUp,
            ),
            ShellScreen::Home if matches!(&key.key, InputKey::Down) => (
                RoutedTarget::Component(ShellComponent::Home),
                ShellCommand::HomeEntryDown,
            ),
            ShellScreen::Home if matches!(&key.key, InputKey::Home) => (
                RoutedTarget::Component(ShellComponent::Home),
                ShellCommand::HomeFirstEntry,
            ),
            ShellScreen::Home if matches!(&key.key, InputKey::End) => (
                RoutedTarget::Component(ShellComponent::Home),
                ShellCommand::HomeLastEntry,
            ),
            ShellScreen::Home if home_action == Some("open") => (
                RoutedTarget::Component(ShellComponent::Home),
                ShellCommand::ActivateSelectedHomeEntry,
            ),
            ShellScreen::Home
                if home_action == Some("power")
                    && !matches!(key.key, InputKey::Escape)
                    && key.is_unmodified_action_key() =>
            {
                (RoutedTarget::Global, ShellCommand::RequestExit)
            }
            _ => (
                RoutedTarget::Component(self.pages.common.focused_component),
                ShellCommand::RecordInput,
            ),
        }
    }

    pub(in crate::session) fn route_exit_confirm_key(
        &self,
        key: &KeyInput,
    ) -> (RoutedTarget, ShellCommand) {
        let target = RoutedTarget::Modal(ShellComponent::ExitDialog);

        if matches!(&key.key, InputKey::BackTab)
            || (matches!(&key.key, InputKey::Tab) && key.modifiers.shift)
        {
            return (target, ShellCommand::FocusPrevious);
        }
        if matches!(&key.key, InputKey::Tab) {
            return (target, ShellCommand::FocusNext);
        }

        if key.is_character('y') || key.is_character('Y') || matches!(&key.key, InputKey::Enter) {
            return (target, ShellCommand::ConfirmExit);
        }

        if key.is_character('r') || key.is_character('R') {
            return (target, ShellCommand::Restart);
        }

        if key.is_character('n') || key.is_character('N') || matches!(&key.key, InputKey::Escape) {
            return (target, ShellCommand::CancelExit);
        }

        (target, ShellCommand::CaptureOverlayInput)
    }

    pub(in crate::session) fn route_popup_key(
        &self,
        key: &KeyInput,
    ) -> (RoutedTarget, ShellCommand) {
        let target = RoutedTarget::Popup(ShellComponent::ContextMenu);

        if self.active_screen() == ShellScreen::Home && self.pages.home.context_menu.is_some() {
            return (
                target,
                ShellCommand::HomeContextInput(InputEvent::Key(key.clone())),
            );
        }
        if self.pages.explorer.explorer_overlay_mode.is_some() {
            return self.route_explorer_overlay_key(key);
        }

        if matches!(&key.key, InputKey::Escape) {
            return (target, ShellCommand::ClosePopup);
        }
        if matches!(&key.key, InputKey::BackTab)
            || (matches!(&key.key, InputKey::Tab) && key.modifiers.shift)
        {
            return (target, ShellCommand::FocusPrevious);
        }
        if matches!(&key.key, InputKey::Tab) {
            return (target, ShellCommand::FocusNext);
        }

        (target, ShellCommand::CaptureOverlayInput)
    }

    pub(in crate::session) fn route_mouse_input(
        &mut self,
        mouse: MouseInput,
        received_at: Instant,
    ) -> (RoutedTarget, ShellCommand) {
        let coordinates = mouse.coordinates();
        let hit = self.hit_map.region_at(coordinates);
        let hit_target = hit.map(|region| region.component);
        let hit_layer = hit.map(|region| region.layer);

        if matches!(
            mouse.kind,
            ui::MouseEventKind::Down(PointerButton::Left)
                | ui::MouseEventKind::Click(PointerButton::Left)
        ) {
            match hit_target {
                Some(ShellComponent::TopBar) => {
                    self.last_click = None;
                    let command = if self.active_screen() == ShellScreen::ExitConfirm {
                        ShellCommand::CancelExit
                    } else {
                        ShellCommand::RequestExit
                    };
                    return (RoutedTarget::Component(ShellComponent::TopBar), command);
                }
                _ => {}
            }
        }

        if (self.status_details_visible() || self.notification_scrollbar_drag.is_some())
            && self.notification_has_active_modal()
            && let Some(routed) = self.route_overlay_mouse(mouse, hit_target, received_at)
        {
            return routed;
        }
        if hit_layer == Some(ShellHitLayer::ShellChrome) && !self.interactive_overlays().is_empty()
        {
            return self.route_shell_chrome_mouse(mouse, hit_target);
        }
        if let Some(routed) = self.route_overlay_mouse(mouse, hit_target, received_at) {
            return routed;
        }

        if !self.notification_has_active_modal()
            && !self.time_sync_dialog_visible
            && self.pages.common.active_popup.is_none()
        {
            if matches!(mouse.kind, ui::MouseEventKind::Down(PointerButton::Left))
                && let Some(column) = self.table_sort_header_at(coordinates)
            {
                return (target_route(hit_target), ShellCommand::SortTable(column));
            }
            if let Some(command) = self.route_touch_pages_pointer(mouse) {
                return (target_route(hit_target), command);
            }
            let coordinates = mouse.coordinates();
            if self.active_screen() == ShellScreen::SystemStatus
                && self.pages.system_status.system_status_widget_drag.is_some()
            {
                match mouse.kind {
                    ui::MouseEventKind::Drag(PointerButton::Left) => {
                        return (
                            RoutedTarget::Component(ShellComponent::SystemStatus),
                            ShellCommand::SystemStatusWidgetDrag(coordinates),
                        );
                    }
                    ui::MouseEventKind::Up(PointerButton::Left) => {
                        return (
                            RoutedTarget::Component(ShellComponent::SystemStatus),
                            ShellCommand::SystemStatusWidgetDrop(coordinates),
                        );
                    }
                    _ => {}
                }
            }
            if self.active_screen() == ShellScreen::Home && self.pages.home.drag.is_some() {
                match mouse.kind {
                    ui::MouseEventKind::Drag(PointerButton::Left) => {
                        return (
                            RoutedTarget::Component(ShellComponent::Home),
                            ShellCommand::HomeDragUpdate(coordinates),
                        );
                    }
                    ui::MouseEventKind::Up(PointerButton::Left) => {
                        return (
                            RoutedTarget::Component(ShellComponent::Home),
                            ShellCommand::HomeDrop(coordinates),
                        );
                    }
                    _ => {}
                }
            }
            if self.active_screen() == ShellScreen::Launcher
                && self.pages.launcher.launcher_drag.is_some()
            {
                match mouse.kind {
                    ui::MouseEventKind::Drag(PointerButton::Left) => {
                        return (
                            RoutedTarget::Component(ShellComponent::Launcher),
                            ShellCommand::LauncherDragUpdate(coordinates),
                        );
                    }
                    ui::MouseEventKind::Up(PointerButton::Left) => {
                        return (
                            RoutedTarget::Component(ShellComponent::Launcher),
                            ShellCommand::LauncherDrop(coordinates),
                        );
                    }
                    _ => {}
                }
            }
            match (self.scrollbar_drag, mouse.kind) {
                (
                    Some(ScrollbarDragState::Explorer { .. }),
                    ui::MouseEventKind::Drag(PointerButton::Left),
                ) => {
                    return (
                        RoutedTarget::Component(ShellComponent::Explorer),
                        ShellCommand::ExplorerDragUpdate(coordinates, mouse.modifiers),
                    );
                }
                (
                    Some(ScrollbarDragState::Explorer { .. }),
                    ui::MouseEventKind::Up(PointerButton::Left),
                ) => {
                    return (
                        RoutedTarget::Component(ShellComponent::Explorer),
                        ShellCommand::ExplorerDrop(coordinates, mouse.modifiers),
                    );
                }
                (
                    Some(ScrollbarDragState::Diagnostics { .. }),
                    ui::MouseEventKind::Drag(PointerButton::Left),
                ) => {
                    return (
                        RoutedTarget::Component(
                            if self.active_screen() == ShellScreen::SystemStatus {
                                ShellComponent::SystemStatus
                            } else {
                                ShellComponent::Diagnostics
                            },
                        ),
                        ShellCommand::DiagnosticsScrollbarDrag(coordinates),
                    );
                }
                (
                    Some(ScrollbarDragState::SystemStatus { .. }),
                    ui::MouseEventKind::Drag(PointerButton::Left),
                ) => {
                    return (
                        RoutedTarget::Component(ShellComponent::SystemStatus),
                        ShellCommand::SystemStatusScrollbarDrag(coordinates),
                    );
                }
                (
                    Some(ScrollbarDragState::SystemStatus { .. }),
                    ui::MouseEventKind::Up(PointerButton::Left),
                ) => {
                    return (
                        RoutedTarget::Component(ShellComponent::SystemStatus),
                        ShellCommand::SystemStatusScrollbarPointerUp,
                    );
                }
                (
                    Some(ScrollbarDragState::Diagnostics { .. }),
                    ui::MouseEventKind::Up(PointerButton::Left),
                ) => {
                    return (
                        RoutedTarget::Component(
                            if self.active_screen() == ShellScreen::SystemStatus {
                                ShellComponent::SystemStatus
                            } else {
                                ShellComponent::Diagnostics
                            },
                        ),
                        ShellCommand::DiagnosticsScrollbarPointerUp,
                    );
                }
                (
                    Some(ScrollbarDragState::Editor { .. }),
                    ui::MouseEventKind::Drag(PointerButton::Left)
                    | ui::MouseEventKind::Up(PointerButton::Left),
                ) => {
                    return (
                        RoutedTarget::Component(ShellComponent::Editor),
                        ShellCommand::EditorPointer(mouse),
                    );
                }
                _ => {}
            }
        }

        if hit_layer == Some(ShellHitLayer::ShellChrome) {
            return self.route_shell_chrome_mouse(mouse, hit_target);
        }

        if self.active_screen() == ShellScreen::FirstRunSetup {
            return self.route_setup_mouse(mouse, hit_target);
        }

        if self.active_screen() == ShellScreen::Clock {
            return self.route_clock_mouse(mouse, hit_target);
        }
        if self.active_screen() == ShellScreen::Browser {
            return (
                RoutedTarget::Component(ShellComponent::Browser),
                ShellCommand::BrowserInput(InputEvent::Mouse(mouse)),
            );
        }

        if self.active_screen() == ShellScreen::Diagnostics {
            return self.route_diagnostics_mouse(mouse, hit_target);
        }
        if self.active_screen() == ShellScreen::SystemStatus {
            return self.route_system_status_mouse(mouse, hit_target, received_at);
        }

        if self.active_screen() == ShellScreen::Explorer {
            return self.route_explorer_mouse(mouse, hit_target, received_at);
        }

        if self.active_screen() == ShellScreen::Launcher {
            return self.route_launcher_mouse(mouse, received_at);
        }

        if self.active_screen() == ShellScreen::CommandLine {
            return (
                RoutedTarget::Component(ShellComponent::CommandLine),
                ShellCommand::CaptureOverlayInput,
            );
        }

        if self.active_screen() == ShellScreen::Editor {
            return (
                RoutedTarget::Component(ShellComponent::Editor),
                ShellCommand::EditorPointer(mouse),
            );
        }

        if self.active_screen() == ShellScreen::Settings {
            return (
                RoutedTarget::Component(ShellComponent::Settings),
                ShellCommand::SettingsPointer(mouse),
            );
        }
        if self.active_screen() == ShellScreen::Management
            && (hit_target == Some(ShellComponent::Management)
                || self.management_pointer_drag_active())
        {
            return (
                RoutedTarget::Component(ShellComponent::Management),
                ShellCommand::ManagementPointer(mouse),
            );
        }
        if self.active_screen() == ShellScreen::Logs
            && (hit_target == Some(ShellComponent::Logs) || self.logs_pointer_drag_active())
        {
            return (
                RoutedTarget::Component(ShellComponent::Logs),
                ShellCommand::LogsPointer(mouse),
            );
        }

        match mouse.kind {
            ui::MouseEventKind::Moved => {
                (target_route(hit_target), ShellCommand::Hover(hit_target))
            }
            ui::MouseEventKind::Down(PointerButton::Right) => {
                self.last_click = None;
                (
                    target_route(hit_target),
                    ShellCommand::OpenContextMenu {
                        target: hit_target,
                        coordinates,
                    },
                )
            }
            ui::MouseEventKind::Down(button @ PointerButton::Left) => {
                if let Some(target) = hit_target {
                    let click = self.register_click(hit_target, coordinates, button, received_at);
                    if target == ShellComponent::HomeEdit {
                        return (RoutedTarget::Component(target), ShellCommand::HomeEdit);
                    }
                    if target == ShellComponent::ClockButton {
                        return (
                            RoutedTarget::Component(target),
                            if button == PointerButton::Left {
                                self.clock_button_activation_command()
                            } else {
                                ShellCommand::Activate {
                                    target,
                                    coordinates,
                                    click,
                                }
                            },
                        );
                    }
                    if self.active_screen() == ShellScreen::Home && target == ShellComponent::Home {
                        return (
                            RoutedTarget::Component(target),
                            ShellCommand::ActivateHomeEntryAt(coordinates, click),
                        );
                    }

                    (
                        RoutedTarget::Component(target),
                        ShellCommand::Activate {
                            target,
                            coordinates,
                            click,
                        },
                    )
                } else {
                    (RoutedTarget::None, ShellCommand::RecordInput)
                }
            }
            _ => (target_route(hit_target), ShellCommand::RecordInput),
        }
    }

    pub(in crate::session) fn route_shell_chrome_mouse(
        &mut self,
        mouse: MouseInput,
        hit_target: Option<ShellComponent>,
    ) -> (RoutedTarget, ShellCommand) {
        let target = target_route(hit_target);

        if self.active_screen() == ShellScreen::Explorer
            && matches!(
                mouse.kind,
                ui::MouseEventKind::Down(_)
                    | ui::MouseEventKind::Up(_)
                    | ui::MouseEventKind::Drag(_)
            )
        {
            self.clear_explorer_pointer_capture();
        }

        match mouse.kind {
            ui::MouseEventKind::Moved => (target, ShellCommand::Hover(hit_target)),
            ui::MouseEventKind::Down(PointerButton::Left)
            | ui::MouseEventKind::Click(PointerButton::Left)
                if hit_target == Some(ShellComponent::StatusBar) =>
            {
                (
                    target,
                    ShellCommand::Activate {
                        target: ShellComponent::StatusBar,
                        coordinates: mouse.coordinates(),
                        click: ClickKind::Single,
                    },
                )
            }
            ui::MouseEventKind::Down(PointerButton::Left)
                if hit_target == Some(ShellComponent::ClockButton) =>
            {
                self.last_click = None;
                (target, self.clock_button_activation_command())
            }
            ui::MouseEventKind::Down(PointerButton::Left)
                if hit_target == Some(ShellComponent::HelpButton) =>
            {
                (target, ShellCommand::OpenPageHelp)
            }
            ui::MouseEventKind::Down(_)
            | ui::MouseEventKind::Up(_)
            | ui::MouseEventKind::Click(_)
            | ui::MouseEventKind::DoubleClick(_)
            | ui::MouseEventKind::Drag(_)
            | ui::MouseEventKind::Scroll(_) => (target, ShellCommand::CaptureOverlayInput),
        }
    }

    pub(in crate::session) fn route_popup_mouse(
        &mut self,
        mouse: MouseInput,
        hit_target: Option<ShellComponent>,
        received_at: Instant,
    ) -> (RoutedTarget, ShellCommand) {
        if self.active_screen() == ShellScreen::Home && self.pages.home.context_menu.is_some() {
            return (
                RoutedTarget::Popup(ShellComponent::ContextMenu),
                ShellCommand::HomeContextInput(InputEvent::Mouse(mouse)),
            );
        }
        let coordinates = mouse.coordinates();

        if hit_target != Some(ShellComponent::ContextMenu) {
            if matches!(mouse.kind, ui::MouseEventKind::Down(_)) {
                return (RoutedTarget::OutsidePopup, ShellCommand::ClosePopup);
            }

            return (
                RoutedTarget::Popup(ShellComponent::ContextMenu),
                ShellCommand::CaptureOverlayInput,
            );
        }

        match mouse.kind {
            ui::MouseEventKind::Moved => (
                RoutedTarget::Popup(ShellComponent::ContextMenu),
                ShellCommand::Hover(Some(ShellComponent::ContextMenu)),
            ),
            ui::MouseEventKind::Down(PointerButton::Left) => {
                let click = self.register_click(
                    Some(ShellComponent::ContextMenu),
                    coordinates,
                    PointerButton::Left,
                    received_at,
                );
                (
                    RoutedTarget::Popup(ShellComponent::ContextMenu),
                    ShellCommand::Activate {
                        target: ShellComponent::ContextMenu,
                        coordinates,
                        click,
                    },
                )
            }
            _ => (
                RoutedTarget::Popup(ShellComponent::ContextMenu),
                ShellCommand::CaptureOverlayInput,
            ),
        }
    }
}

// Share the overlay focus bindings so Shift+Tab and both arrow axes behave alike.

#[cfg(test)]
#[path = "../../../../tests/unit/session/controller/input_routing/notification_scroll_input_tests.rs"]
mod notification_scroll_input_tests;
