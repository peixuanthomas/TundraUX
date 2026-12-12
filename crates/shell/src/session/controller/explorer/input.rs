use crate::session::overlays::ResolvedExplorerOverlay;
use crate::session::*;
use ui::ExplorerFocus;
use workspace_protocol::BackAction;

impl ShellSession {
    pub(in crate::session) fn explorer_back(
        &self,
    ) -> Option<(BackAction, (RoutedTarget, ShellCommand))> {
        if self.resolved_explorer_overlay().is_some() {
            return Some((
                BackAction::Cancel,
                self.route_explorer_key(&KeyInput::new(InputKey::Escape)),
            ));
        }
        let state = self.app.explorer_state()?;
        let (action, command) = if state.drag.is_some()
            || matches!(
                self.scrollbar_drag,
                Some(
                    ScrollbarDragState::Explorer { .. }
                        | ScrollbarDragState::ExplorerLocations { .. }
                )
            ) {
            (BackAction::Cancel, ShellCommand::ExplorerCancelDrag)
        } else if self.pages.explorer.explorer_input_mode == ExplorerInputMode::Address {
            (BackAction::Cancel, ShellCommand::CancelExplorerInput)
        } else if self.pages.explorer.explorer_input_mode == ExplorerInputMode::Search {
            (BackAction::Cancel, ShellCommand::ExplorerClearFilter)
        } else if state.selection_mode || state.selected_paths.len() > 1 {
            (BackAction::Cancel, ShellCommand::ExplorerCancelSelection)
        } else if !state.query.is_empty() {
            (BackAction::Cancel, ShellCommand::ExplorerClearFilter)
        } else if matches!(
            self.pages.explorer.explorer_purpose,
            ExplorerPurpose::EditorOpen | ExplorerPurpose::EditorSaveAs { .. }
        ) {
            (BackAction::PreviousPage, ShellCommand::CloseExplorer)
        } else if !state.back_history.is_empty() {
            (BackAction::PreviousLocation, ShellCommand::ExplorerOpenBack)
        } else {
            return None;
        };
        Some((
            action,
            (RoutedTarget::Component(ShellComponent::Explorer), command),
        ))
    }

    pub(in crate::session) fn route_explorer_key(
        &self,
        key: &KeyInput,
    ) -> (RoutedTarget, ShellCommand) {
        let target = RoutedTarget::Component(ShellComponent::Explorer);

        // Repeated action keys must not submit a dialog twice or open a file again while held.
        // Character/backspace repeats remain useful in name and search inputs.
        if key.phase != InputPhase::Press && matches!(key.key, InputKey::Enter | InputKey::Escape) {
            return (target, ShellCommand::CaptureOverlayInput);
        }

        if matches!(
            self.resolved_explorer_overlay(),
            Some(ResolvedExplorerOverlay::Input(_))
        ) {
            return (
                target,
                ShellCommand::ExplorerEditInput(InputEvent::Key(key.clone())),
            );
        }
        if self.resolved_explorer_overlay() == Some(ResolvedExplorerOverlay::Archive) {
            return (
                target,
                ShellCommand::ExplorerArchiveInput(InputEvent::Key(key.clone())),
            );
        }
        if self.resolved_explorer_overlay().is_some()
            && let Some(command) = explorer_overlay_navigation_command(key)
        {
            return (target, command);
        }

        match self.resolved_explorer_overlay() {
            Some(ResolvedExplorerOverlay::RestoreConflict) => {
                if key.phase != InputPhase::Press || key.has_non_shift_modifier() {
                    return (target, ShellCommand::CaptureOverlayInput);
                }
                return match &key.key {
                    InputKey::Enter | InputKey::Char(' ') if key.is_unmodified_action_key() => {
                        (target, ShellCommand::ExplorerOverlayActivate)
                    }
                    InputKey::Char('k' | 'K') => (target, ShellCommand::ExplorerRestoreKeepBoth),
                    InputKey::Char('r' | 'R') => (target, ShellCommand::ExplorerRestoreReplace),
                    InputKey::Escape | InputKey::Char('n' | 'N') => {
                        (target, ShellCommand::ExplorerRestoreCancel)
                    }
                    _ => (target, ShellCommand::CaptureOverlayInput),
                };
            }
            Some(ResolvedExplorerOverlay::OperationConflict) => {
                if key.phase != InputPhase::Press || key.has_non_shift_modifier() {
                    return (target, ShellCommand::CaptureOverlayInput);
                }
                return match &key.key {
                    InputKey::Enter | InputKey::Char(' ') if key.is_unmodified_action_key() => {
                        (target, ShellCommand::ExplorerOverlayActivate)
                    }
                    InputKey::Char('k' | 'K') => (target, ShellCommand::ExplorerConflictKeepBoth),
                    InputKey::Char('r' | 'R') => (target, ShellCommand::ExplorerConflictReplace),
                    InputKey::Char('s' | 'S') => (target, ShellCommand::ExplorerConflictSkip),
                    InputKey::Char('a' | 'A') if self.pages.explorer.archive_dialog.is_none() => {
                        (target, ShellCommand::ExplorerConflictToggleApplyToRemaining)
                    }
                    InputKey::Escape | InputKey::Char('n' | 'N') => {
                        (target, ShellCommand::ExplorerConflictCancel)
                    }
                    _ => (target, ShellCommand::CaptureOverlayInput),
                };
            }
            Some(ResolvedExplorerOverlay::Input(_) | ResolvedExplorerOverlay::Archive) => {
                unreachable!()
            }
            Some(ResolvedExplorerOverlay::Semantic(_)) => {
                return self.route_explorer_overlay_key(key);
            }
            Some(ResolvedExplorerOverlay::PendingDialog(kind)) => {
                let confirm = match kind {
                    app::explorer::ExplorerDialogKind::DeleteToTrash => {
                        ShellCommand::ExplorerConfirmDelete
                    }
                    app::explorer::ExplorerDialogKind::DumpTrash => {
                        ShellCommand::ExplorerConfirmDumpTrash
                    }
                };
                if key.phase != InputPhase::Press || key.has_non_shift_modifier() {
                    return (target, ShellCommand::CaptureOverlayInput);
                }
                return match &key.key {
                    InputKey::Enter | InputKey::Char(' ') if key.is_unmodified_action_key() => (
                        target,
                        if self.pages.explorer.explorer_overlay_selection == 0 {
                            confirm.clone()
                        } else {
                            ShellCommand::CancelExplorerInput
                        },
                    ),
                    InputKey::Escape if key.is_unmodified_action_key() => {
                        (target, ShellCommand::CancelExplorerInput)
                    }
                    InputKey::Char('y' | 'Y') => (target, confirm),
                    InputKey::Char('n' | 'N') => (target, ShellCommand::CancelExplorerInput),
                    _ => (target, ShellCommand::CaptureOverlayInput),
                };
            }
            None => {}
        }

        if key.key == InputKey::Escape {
            return self
                .explorer_back()
                .map_or((target, ShellCommand::Noop), |(_, route)| route);
        }
        if matches!(key.key, InputKey::Tab | InputKey::BackTab) && !key.has_non_shift_modifier() {
            return (
                target,
                ShellCommand::ExplorerMoveFocus(
                    key.key == InputKey::BackTab || key.modifiers.shift,
                ),
            );
        }
        let focus = self.pages.explorer.explorer_focus;
        if matches!(
            self.pages.explorer.explorer_purpose,
            ExplorerPurpose::EditorSaveAs { .. }
        ) && self.pages.explorer.explorer_input_mode == ExplorerInputMode::Browse
            && (matches!(focus, ExplorerFocus::SavePicker(_))
                || (key.key == InputKey::F(10) && key.is_unmodified_action_key()))
            && !(matches!(key.key, InputKey::Char('l' | 'L'))
                && (key.modifiers.control || key.modifiers.super_key))
        {
            return (
                target,
                ShellCommand::ExplorerSavePickerInput(InputEvent::Key(key.clone())),
            );
        }

        if matches!(
            self.pages.explorer.explorer_input_mode,
            ExplorerInputMode::Address | ExplorerInputMode::Search
        ) {
            return match &key.key {
                InputKey::Enter => (target, ShellCommand::SubmitExplorerInput),
                InputKey::Left
                | InputKey::Right
                | InputKey::Home
                | InputKey::End
                | InputKey::Delete
                | InputKey::Backspace
                | InputKey::Char(_)
                | InputKey::Space => (
                    target,
                    ShellCommand::ExplorerEditInput(InputEvent::Key(key.clone())),
                ),
                _ => (target, ShellCommand::RecordInput),
            };
        }

        if focus == ExplorerFocus::Sidebar
            && key.is_unmodified_action_key()
            && matches!(
                key.key,
                InputKey::Up | InputKey::Down | InputKey::Home | InputKey::End
            )
        {
            return (
                target,
                ShellCommand::ExplorerMoveQuickLocation(key.key.clone()),
            );
        }
        if focus != ExplorerFocus::Files
            && key.is_unmodified_action_key()
            && matches!(
                key.key,
                InputKey::Enter | InputKey::Space | InputKey::Char(' ')
            )
        {
            return (
                target,
                if key.phase == InputPhase::Press {
                    ShellCommand::ExplorerActivateFocus
                } else {
                    ShellCommand::Noop
                },
            );
        }

        let is_trash = self
            .app
            .explorer_state()
            .is_some_and(|state| state.current_location.is_trash());
        if focus == ExplorerFocus::Files
            && self
                .app
                .explorer_state()
                .is_some_and(|state| state.selection_mode)
            && key.is_unmodified_action_key()
            && matches!(
                key.key,
                InputKey::Enter | InputKey::Space | InputKey::Char(' ')
            )
        {
            return (
                target,
                if key.phase == InputPhase::Press {
                    ShellCommand::ExplorerToggleSelection
                } else {
                    ShellCommand::Noop
                },
            );
        }
        match &key.key {
            InputKey::Char('l' | 'L') if key.modifiers.control || key.modifiers.super_key => {
                (target, ShellCommand::BeginExplorerAddress)
            }
            InputKey::Left if key.is_unmodified_action_key() || key.modifiers.alt => {
                (target, ShellCommand::ExplorerOpenBack)
            }
            InputKey::Right if key.is_unmodified_action_key() || key.modifiers.alt => {
                (target, ShellCommand::ExplorerOpenForward)
            }
            InputKey::Up
            | InputKey::Down
            | InputKey::Home
            | InputKey::End
            | InputKey::PageUp
            | InputKey::PageDown
                if focus == ExplorerFocus::Files
                    && !key.modifiers.alt
                    && (key.modifiers.control
                        || key.modifiers.super_key
                        || matches!(
                            key.key,
                            InputKey::Home | InputKey::End | InputKey::PageUp | InputKey::PageDown
                        )) =>
            {
                use app::explorer::ExplorerSelectionMode;
                let toggle = key.modifiers.control || key.modifiers.super_key;
                let mode = match (key.modifiers.shift, toggle) {
                    (true, true) => ExplorerSelectionMode::AddRange,
                    (true, false) => ExplorerSelectionMode::Range,
                    (false, true) => ExplorerSelectionMode::FocusOnly,
                    (false, false) => ExplorerSelectionMode::Replace,
                };
                (
                    target,
                    ShellCommand::ExplorerNavigateSelection(key.key.clone(), mode),
                )
            }
            InputKey::F(10) if key.modifiers.shift && !key.has_non_shift_modifier() => {
                (target, ShellCommand::ExplorerContextMenu)
            }
            InputKey::Up if key.modifiers.alt => (target, ShellCommand::ExplorerOpenParent),
            InputKey::Up if focus == ExplorerFocus::Files && key.modifiers.shift => {
                (target, ShellCommand::ExplorerPreviousExtend)
            }
            InputKey::Down if focus == ExplorerFocus::Files && key.modifiers.shift => {
                (target, ShellCommand::ExplorerNextExtend)
            }
            InputKey::Up if focus == ExplorerFocus::Files => {
                (target, ShellCommand::ExplorerPrevious)
            }
            InputKey::Down if focus == ExplorerFocus::Files => (target, ShellCommand::ExplorerNext),
            InputKey::Enter
                if focus == ExplorerFocus::Files
                    && key.modifiers.shift
                    && !key.has_non_shift_modifier() =>
            {
                (target, ShellCommand::ExplorerToggleFocused)
            }
            InputKey::Enter if focus == ExplorerFocus::Files && !is_trash => {
                (target, ShellCommand::ExplorerOpenSelected)
            }
            InputKey::Backspace => (target, ShellCommand::ExplorerOpenParent),
            InputKey::Delete if !is_trash => (target, ShellCommand::ExplorerDelete),
            InputKey::F(2) if !is_trash => (target, ShellCommand::BeginExplorerRename),
            InputKey::F(5) if key.is_unmodified_action_key() => (
                target,
                ShellCommand::ExplorerToolbarShortcut(ui::ExplorerToolbarAction::Refresh),
            ),
            InputKey::F(6) if key.phase == InputPhase::Press && key.is_unmodified_action_key() => (
                target,
                ShellCommand::ExplorerToolbarShortcut(ui::ExplorerToolbarAction::Sort),
            ),
            InputKey::Char('o' | 'O') if !key.has_non_shift_modifier() => (
                target,
                ShellCommand::ExplorerToolbarShortcut(ui::ExplorerToolbarAction::Options),
            ),
            InputKey::Char('a' | 'A')
                if key.modifiers.shift && (key.modifiers.control || key.modifiers.super_key) =>
            {
                (target, ShellCommand::ExplorerClearSelection)
            }
            InputKey::Char('i' | 'I') if key.modifiers.control || key.modifiers.super_key => {
                (target, ShellCommand::ExplorerInvertSelection)
            }
            InputKey::Char('z' | 'Z')
                if (key.modifiers.control || key.modifiers.super_key)
                    && !key.modifiers.shift
                    && !key.modifiers.alt =>
            {
                (target, ShellCommand::ExplorerUndo)
            }
            InputKey::Char('a' | 'A') if key.modifiers.control || key.modifiers.super_key => {
                (target, ShellCommand::ExplorerSelectAll)
            }
            InputKey::Char('a' | 'A')
                if !is_trash && self.can_manage_launcher() && !key.has_non_shift_modifier() =>
            {
                (target, ShellCommand::ExplorerAddToLauncher)
            }
            InputKey::Char(' ') | InputKey::Space if focus == ExplorerFocus::Files => {
                (target, ShellCommand::ExplorerToggleFocused)
            }
            InputKey::Char('f' | 'F') if key.modifiers.control || key.modifiers.super_key => {
                (target, ShellCommand::BeginExplorerSearch)
            }
            InputKey::Char('h' | 'H') if !key.has_non_shift_modifier() => {
                (target, ShellCommand::ExplorerToggleHidden)
            }
            InputKey::Char('r' | 'R') if is_trash && !key.has_non_shift_modifier() => {
                (target, ShellCommand::ExplorerRestore)
            }
            InputKey::Char('c' | 'C')
                if !is_trash
                    && !key.modifiers.alt
                    && !key.modifiers.hyper
                    && !key.modifiers.meta =>
            {
                (target, ShellCommand::ExplorerCopy)
            }
            InputKey::Char('x' | 'X')
                if !is_trash
                    && !key.modifiers.alt
                    && !key.modifiers.hyper
                    && !key.modifiers.meta =>
            {
                (target, ShellCommand::ExplorerCut)
            }
            InputKey::Char('v' | 'V')
                if !is_trash
                    && !key.modifiers.alt
                    && !key.modifiers.hyper
                    && !key.modifiers.meta =>
            {
                (target, ShellCommand::ExplorerPaste)
            }
            InputKey::Char('d' | 'D') if !is_trash && !key.has_non_shift_modifier() => {
                (target, ShellCommand::ExplorerDelete)
            }
            // Without enhanced key reporting Ctrl+Shift+N also arrives as Ctrl+N.
            InputKey::Char('n' | 'N')
                if !is_trash
                    && key.phase == InputPhase::Press
                    && key.modifiers.is_control()
                    && !key.modifiers.alt
                    && !key.modifiers.super_key
                    && !key.modifiers.hyper
                    && !key.modifiers.meta =>
            {
                (target, ShellCommand::BeginExplorerNewFolder)
            }
            InputKey::Char('n' | 'N' | 'f' | 'F') if !is_trash && !key.has_non_shift_modifier() => {
                (target, ShellCommand::BeginExplorerNewFolder)
            }
            InputKey::Char('t' | 'T') if !is_trash && !key.has_non_shift_modifier() => {
                (target, ShellCommand::BeginExplorerNewTextFile)
            }
            InputKey::Char('r' | 'R') if !is_trash && !key.has_non_shift_modifier() => {
                (target, ShellCommand::BeginExplorerRename)
            }
            InputKey::Char('s' | 'S' | '/') if !key.has_non_shift_modifier() => {
                (target, ShellCommand::BeginExplorerSearch)
            }
            _ => (target, ShellCommand::RecordInput),
        }
    }

    pub(in crate::session) fn route_explorer_overlay_key(
        &self,
        key: &KeyInput,
    ) -> (RoutedTarget, ShellCommand) {
        let target = RoutedTarget::Component(ShellComponent::Explorer);
        if key.phase == InputPhase::Press
            && !key.modifiers.alt
            && let Some(ui::ExplorerOverlayViewModel::ContextMenu(menu)) =
                self.to_explorer_layout_view_model().overlay
        {
            let command_modifier = key.modifiers.control || key.modifiers.super_key;
            let id = match key.key {
                InputKey::Char('a' | 'A') if command_modifier && key.modifiers.shift => {
                    Some("clear-selection")
                }
                InputKey::Char('a' | 'A') if command_modifier => Some("select-all"),
                InputKey::Char('i' | 'I') if command_modifier => Some("invert-selection"),
                InputKey::Char('z' | 'Z') if command_modifier && !key.modifiers.shift => {
                    Some("undo")
                }
                InputKey::Char('c' | 'C') => Some("copy"),
                InputKey::Char('x' | 'X') => Some("cut"),
                InputKey::Char('v' | 'V') => Some("paste"),
                InputKey::Char('d' | 'D') if !key.has_non_shift_modifier() => Some("delete"),
                InputKey::F(2) if key.is_unmodified_action_key() => Some("rename"),
                InputKey::F(5) if key.is_unmodified_action_key() => Some("refresh"),
                InputKey::F(6) if key.is_unmodified_action_key() => Some("sort"),
                InputKey::Char('n' | 'N') if !key.has_non_shift_modifier() => Some("new-folder"),
                InputKey::Char('t' | 'T') if !key.has_non_shift_modifier() => Some("new-text"),
                InputKey::Char('o' | 'O') if !key.has_non_shift_modifier() => Some("options"),
                InputKey::Char('r' | 'R') if !key.has_non_shift_modifier() => Some("restore"),
                InputKey::Delete if key.is_unmodified_action_key() => Some("delete"),
                _ => None,
            };
            if let Some(index) = id.and_then(|id| {
                menu.items
                    .iter()
                    .position(|item| item.id == id && item.enabled)
            }) {
                return (target, ShellCommand::ExplorerContextItem(index));
            }
        }
        if let Some(command) = explorer_overlay_navigation_command(key) {
            return (target, command);
        }
        if key.phase != InputPhase::Press || key.has_non_shift_modifier() {
            return (target, ShellCommand::CaptureOverlayInput);
        }
        let can_add_to_launcher = matches!(
            self.to_explorer_layout_view_model().overlay.as_ref(),
            Some(ui::ExplorerOverlayViewModel::ContextMenu(menu))
                if menu.items.iter().any(|item| {
                    item.id == "add-to-launcher" && item.enabled
                })
        );
        match &key.key {
            InputKey::Escape => (target, ShellCommand::ClosePopup),
            InputKey::Enter | InputKey::Char(' ') => {
                (target, ShellCommand::ExplorerOverlayActivate)
            }
            InputKey::Char('a' | 'A') if can_add_to_launcher => {
                (target, ShellCommand::ExplorerAddToLauncher)
            }
            _ => (target, ShellCommand::CaptureOverlayInput),
        }
    }

    pub(in crate::session) fn clear_explorer_pointer_capture(&mut self) {
        let _ = self.update_explorer_state(|state| {
            state.drag = None;
        });
        self.clear_explorer_scrollbar_drag();
        self.last_click = None;
    }

    pub(in crate::session) fn route_explorer_mouse(
        &mut self,
        mouse: MouseInput,
        hit_target: Option<ShellComponent>,
        received_at: Instant,
    ) -> (RoutedTarget, ShellCommand) {
        let coordinates = mouse.coordinates();
        let target = RoutedTarget::Component(ShellComponent::Explorer);
        if self.resolved_explorer_overlay() == Some(ResolvedExplorerOverlay::Archive) {
            return (
                target,
                ShellCommand::ExplorerArchiveInput(InputEvent::Mouse(mouse)),
            );
        }
        if matches!(
            self.resolved_explorer_overlay(),
            Some(ResolvedExplorerOverlay::Input(_))
        ) {
            return (
                target,
                ShellCommand::ExplorerEditInput(InputEvent::Mouse(mouse)),
            );
        }

        if matches!(mouse.kind, ui::MouseEventKind::Down(PointerButton::Left))
            && matches!(
                self.resolved_explorer_overlay(),
                Some(ResolvedExplorerOverlay::Semantic(
                    ExplorerOverlayMode::ContextMenu { .. } | ExplorerOverlayMode::MoreActions
                ))
            )
            && self.explorer_hit_target_at(coordinates).is_none()
        {
            self.clear_explorer_pointer_capture();
            return (target, ShellCommand::ClosePopup);
        }

        if self.resolved_explorer_overlay().is_some()
            && let ui::MouseEventKind::Scroll(direction) = mouse.kind
        {
            return (
                target,
                if matches!(direction, ScrollDirection::Up | ScrollDirection::Left) {
                    ShellCommand::ExplorerOverlayPrevious
                } else {
                    ShellCommand::ExplorerOverlayNext
                },
            );
        }

        if hit_target != Some(ShellComponent::Explorer) {
            if matches!(
                mouse.kind,
                ui::MouseEventKind::Down(_)
                    | ui::MouseEventKind::Up(_)
                    | ui::MouseEventKind::Drag(_)
            ) {
                self.clear_explorer_pointer_capture();
            }
            return match mouse.kind {
                ui::MouseEventKind::Moved => {
                    (target_route(hit_target), ShellCommand::Hover(hit_target))
                }
                ui::MouseEventKind::Down(_)
                | ui::MouseEventKind::Up(_)
                | ui::MouseEventKind::Click(_)
                | ui::MouseEventKind::DoubleClick(_)
                | ui::MouseEventKind::Drag(_)
                | ui::MouseEventKind::Scroll(_) => {
                    (target_route(hit_target), ShellCommand::CaptureOverlayInput)
                }
            };
        }

        match mouse.kind {
            ui::MouseEventKind::Moved => {
                (target_route(hit_target), ShellCommand::Hover(hit_target))
            }
            ui::MouseEventKind::Down(PointerButton::Right)
                if self.resolved_explorer_overlay().is_some() =>
            {
                (target, ShellCommand::CaptureOverlayInput)
            }
            ui::MouseEventKind::Down(PointerButton::Right) => {
                self.last_click = None;
                (
                    target,
                    ShellCommand::OpenContextMenu {
                        target: Some(ShellComponent::Explorer),
                        coordinates,
                    },
                )
            }
            ui::MouseEventKind::Down(PointerButton::Left) => {
                let click = self.register_click(
                    Some(ShellComponent::Explorer),
                    coordinates,
                    PointerButton::Left,
                    received_at,
                );
                (
                    target,
                    ShellCommand::ExplorerPointerDown(coordinates, click, mouse.modifiers),
                )
            }
            ui::MouseEventKind::Drag(PointerButton::Left) => (
                target,
                ShellCommand::ExplorerDragUpdate(coordinates, mouse.modifiers),
            ),
            ui::MouseEventKind::Up(PointerButton::Left) => (
                target,
                ShellCommand::ExplorerDrop(coordinates, mouse.modifiers),
            ),
            ui::MouseEventKind::Scroll(ScrollDirection::Up) => {
                (target, ShellCommand::ExplorerScroll(-3))
            }
            ui::MouseEventKind::Scroll(ScrollDirection::Down) => {
                (target, ShellCommand::ExplorerScroll(3))
            }
            ui::MouseEventKind::Down(_)
            | ui::MouseEventKind::Up(_)
            | ui::MouseEventKind::Click(_)
            | ui::MouseEventKind::DoubleClick(_)
            | ui::MouseEventKind::Drag(_)
            | ui::MouseEventKind::Scroll(_) => (target, ShellCommand::RecordInput),
        }
    }
}

fn explorer_overlay_navigation_command(key: &KeyInput) -> Option<ShellCommand> {
    if key.phase == InputPhase::Release || key.has_non_shift_modifier() {
        return None;
    }
    match key.key {
        InputKey::BackTab => Some(ShellCommand::ExplorerOverlayPrevious),
        InputKey::Tab if key.modifiers.shift => Some(ShellCommand::ExplorerOverlayPrevious),
        InputKey::Tab => Some(ShellCommand::ExplorerOverlayNext),
        InputKey::Left | InputKey::Up if key.is_unmodified_action_key() => {
            Some(ShellCommand::ExplorerOverlayPrevious)
        }
        InputKey::Right | InputKey::Down if key.is_unmodified_action_key() => {
            Some(ShellCommand::ExplorerOverlayNext)
        }
        _ => None,
    }
}
