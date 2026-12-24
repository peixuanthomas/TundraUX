use crate::session::*;

impl ShellSession {
    pub(in crate::session) fn route_setup_key(
        &self,
        key: &KeyInput,
    ) -> (RoutedTarget, ShellCommand) {
        let view = self.to_setup_view_model();
        let target = RoutedTarget::Component(ShellComponent::Wizard(
            view.interaction.focused.unwrap_or("Wizard"),
        ));
        if !key.phase.is_press_like() || view.page.saving {
            return (target, ShellCommand::Noop);
        }
        use crate::process_host::registry::Entry;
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
        let pressing = key.phase == InputPhase::Press;
        let layout = ui::setup_layout(self.touch_main(), &view);
        let command = shortcut
            .and_then(|key| {
                let command = Entry::Setup.command(key)?;
                view.keyboard_action(command, key, pressing, &layout)
            })
            .map_or(ShellCommand::RecordInput, ShellCommand::WizardInput);
        (target, command)
    }

    pub(in crate::session) fn setup_control_at(
        &self,
        point: CellPosition,
    ) -> Option<ui::WizardControl> {
        let model = self.to_setup_view_model();
        let layout = ui::setup_layout(self.touch_main(), &model);
        layout.button_at(point).cloned()
    }

    pub(in crate::session) fn setup_button_at(
        &self,
        point: CellPosition,
    ) -> Option<ui::components::ButtonRegion> {
        let control = self.setup_control_at(point)?;
        Some(ui::components::ButtonRegion {
            id: control.automation_id.clone().into(),
            area: control.area,
            disabled: !control.enabled,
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
