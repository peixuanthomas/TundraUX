use crate::session::*;

impl ShellSession {
    pub(in crate::session) fn route_setup_key(
        &self,
        key: &KeyInput,
    ) -> (RoutedTarget, ShellCommand) {
        let component = self.setup_active_key_component();
        let target = RoutedTarget::Component(component);
        if !key.phase.is_press_like() || self.pages.setup.model().saving {
            return (target, ShellCommand::Noop);
        }
        let pressing = key.phase == InputPhase::Press;
        let scrollable_list = matches!(
            component,
            ShellComponent::SetupTimezone | ShellComponent::SetupTheme
        );
        use crate::process_host::registry::Entry;
        use tundra_sdk::help::Key;
        // Shift can remain down while moving through wizard choices.
        let shortcut = if key.modifiers.shift
            && !matches!(
                key.key,
                InputKey::Tab | InputKey::BackTab | InputKey::Enter | InputKey::F(_)
            ) {
            let mut plain = key.clone();
            plain.modifiers.shift = false;
            plain.shortcut()
        } else {
            key.shortcut()
        };
        let direction = if matches!(
            shortcut,
            Some(Key::BackTab | Key::Left | Key::Up | Key::PageUp | Key::Home)
        ) {
            -1
        } else {
            1
        };
        let command = match shortcut.and_then(|key| Entry::Setup.command(key)) {
            Some("submit") if pressing => ShellCommand::SetupPrimaryAction,
            Some("back") if pressing => ShellCommand::SetupPreviousStep,
            Some("defaults") if pressing => ShellCommand::SetupUseDefaults,
            Some("activate") if pressing => ShellCommand::SetupActivateFocused,
            Some("enter") if pressing => match component {
                ShellComponent::SetupReviewLanguageTime | ShellComponent::SetupReviewThemeFrame => {
                    ShellCommand::SetupActivateFocused
                }
                ShellComponent::SetupBack => ShellCommand::SetupPreviousStep,
                ShellComponent::SetupDefaults => ShellCommand::SetupUseDefaults,
                _ => ShellCommand::SetupPrimaryAction,
            },
            Some("focus") => ShellCommand::SetupFocus(direction),
            Some("choice") => ShellCommand::SetupChoice(direction),
            Some("list") => match component {
                ShellComponent::SetupLanguage => ShellCommand::SetupLanguageDelta(direction),
                ShellComponent::SetupTimezone => ShellCommand::SetupTimezoneDelta(direction),
                ShellComponent::SetupTheme => ShellCommand::SetupThemeDelta(direction),
                _ => ShellCommand::SetupFocus(direction),
            },
            Some("page") if scrollable_list => ShellCommand::SetupListPage(direction),
            Some("ends") if scrollable_list => ShellCommand::SetupChoice(if direction < 0 {
                isize::MIN
            } else {
                isize::MAX
            }),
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
            ui::MouseEventKind::Scroll(ScrollDirection::Up | ScrollDirection::Down) => {
                ShellCommand::TouchPagesPointer(mouse)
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
