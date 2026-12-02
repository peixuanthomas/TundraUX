use crate::session::*;

impl ShellSession {
    pub(in crate::session) fn route_setup_key(
        &self,
        key: &KeyInput,
    ) -> (RoutedTarget, ShellCommand) {
        let component = self.setup_active_key_component();
        let target = RoutedTarget::Component(component);
        if !key.phase.is_press_like() || self.pages.setup.setup_saving {
            return (target, ShellCommand::Noop);
        }
        let pressing = key.phase == InputPhase::Press;
        let scrollable_list = matches!(
            component,
            ShellComponent::SetupTimezone | ShellComponent::SetupTheme
        );
        if key.has_non_shift_modifier() {
            if pressing && key.modifiers.is_control_only() && key.key == InputKey::Enter {
                return (target, ShellCommand::SetupPrimaryAction);
            }
            if pressing
                && key.modifiers.alt
                && !key.modifiers.is_control()
                && !key.modifiers.super_key
                && !key.modifiers.hyper
                && !key.modifiers.meta
                && key.key == InputKey::Left
            {
                return (target, ShellCommand::SetupPreviousStep);
            }
            return (target, ShellCommand::RecordInput);
        }
        let command = match key.key {
            InputKey::F(9) if pressing && key.is_unmodified_action_key() => {
                ShellCommand::SetupUseDefaults
            }
            InputKey::Enter if pressing && key.is_unmodified_action_key() => match component {
                ShellComponent::SetupBack => ShellCommand::SetupPreviousStep,
                ShellComponent::SetupDefaults => ShellCommand::SetupUseDefaults,
                _ => ShellCommand::SetupPrimaryAction,
            },
            InputKey::F(10) if pressing && key.is_unmodified_action_key() => {
                ShellCommand::SetupPrimaryAction
            }
            InputKey::BackTab => ShellCommand::SetupFocus(-1),
            InputKey::Tab => ShellCommand::SetupFocus(if key.modifiers.shift { -1 } else { 1 }),
            InputKey::Left => ShellCommand::SetupChoice(-1),
            InputKey::Right => ShellCommand::SetupChoice(1),
            InputKey::Up | InputKey::Down => {
                let direction = if key.key == InputKey::Up { -1 } else { 1 };
                match component {
                    ShellComponent::SetupLanguage => ShellCommand::SetupLanguageDelta(direction),
                    ShellComponent::SetupTimezone => ShellCommand::SetupTimezoneDelta(direction),
                    ShellComponent::SetupTheme => ShellCommand::SetupThemeDelta(direction),
                    _ => ShellCommand::SetupFocus(direction),
                }
            }
            InputKey::PageUp if scrollable_list => ShellCommand::SetupListPage(-1),
            InputKey::PageDown if scrollable_list => ShellCommand::SetupListPage(1),
            InputKey::Home if scrollable_list => ShellCommand::SetupChoice(isize::MIN),
            InputKey::End if scrollable_list => ShellCommand::SetupChoice(isize::MAX),
            InputKey::Char(' ') if pressing => ShellCommand::SetupActivateFocused,
            _ => ShellCommand::RecordInput,
        };
        (target, command)
    }

    pub(in crate::session) fn setup_button_at(
        &self,
        point: CellPosition,
    ) -> Option<ui::components::ButtonRegion> {
        let model = self.to_setup_view_model();
        let layout = ui::setup_layout(self.touch_main(), &model);
        SETUP_FIELDS.into_iter().find_map(|field| {
            let (index, area) = setup_option_at(&layout, field, point)?;
            Some(ui::components::ButtonRegion {
                id: model.button_id(field, index).into(),
                area,
                disabled: !model.option_enabled(field, index),
            })
        })
    }

    pub(in crate::session) fn route_setup_mouse(
        &mut self,
        mouse: MouseInput,
        hit_target: Option<ShellComponent>,
    ) -> (RoutedTarget, ShellCommand) {
        let target = target_route(hit_target);
        let coordinates = mouse.coordinates();
        let command = match mouse.kind {
            ui::MouseEventKind::Moved => ShellCommand::Hover(hit_target),
            ui::MouseEventKind::Scroll(direction) => {
                let delta = match direction {
                    ScrollDirection::Up => -1,
                    ScrollDirection::Down => 1,
                    _ => return (target, ShellCommand::RecordInput),
                };
                match hit_target {
                    Some(ShellComponent::SetupLanguage) => ShellCommand::SetupLanguageDelta(delta),
                    Some(ShellComponent::SetupTimezone) => ShellCommand::SetupTimezoneDelta(delta),
                    Some(ShellComponent::SetupTheme) => ShellCommand::SetupThemeDelta(delta),
                    _ => ShellCommand::TouchPagesPointer(mouse),
                }
            }
            ui::MouseEventKind::Down(PointerButton::Left)
            | ui::MouseEventKind::Click(PointerButton::Left) => {
                if let Some(target) = hit_target {
                    ShellCommand::ActivateSetup {
                        target,
                        coordinates,
                    }
                } else {
                    ShellCommand::RecordInput
                }
            }
            ui::MouseEventKind::Down(PointerButton::Right) => {
                self.last_click = None;
                ShellCommand::CaptureOverlayInput
            }
            _ => ShellCommand::RecordInput,
        };
        (target, command)
    }
}
