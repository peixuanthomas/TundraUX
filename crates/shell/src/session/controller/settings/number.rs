use super::*;

impl ShellSession {
    pub(super) fn open_settings_number(&mut self, field: ui::SettingsField) -> bool {
        self.begin_workspace_draft();
        use ui::SettingsField as Field;
        let config = self.app.storage_config();
        let editor = self.current_editor_config();
        let sections = self.pages.settings.model().sections;
        let phase_index = sections.phase_index(field);
        let (value, minimum, maximum, step) = match field {
            Field::AnimationSpeed => (
                u32::from(
                    self.app
                        .active_appearance()
                        .unwrap()
                        .normalized_animation_speed_percent(),
                ),
                u32::from(storage::MIN_ANIMATION_SPEED_PERCENT),
                u32::from(storage::MAX_ANIMATION_SPEED_PERCENT),
                u32::from(storage::ANIMATION_SPEED_STEP_PERCENT),
            ),
            Field::SystemLowAvailable | Field::SystemCriticalAvailable => (
                u32::from(if field == Field::SystemLowAvailable {
                    config.system_status.low_available_gib
                } else {
                    config.system_status.critical_available_gib
                }),
                u32::from(storage::SYSTEM_STATUS_MIN_AVAILABLE_GIB),
                u32::from(storage::SYSTEM_STATUS_MAX_AVAILABLE_GIB),
                1,
            ),
            Field::SystemLowPercentage | Field::SystemCriticalPercentage => (
                u32::from(if field == Field::SystemLowPercentage {
                    config.system_status.low_percentage
                } else {
                    config.system_status.critical_percentage
                }),
                u32::from(storage::SYSTEM_STATUS_MIN_PERCENTAGE),
                u32::from(storage::SYSTEM_STATUS_MAX_PERCENTAGE),
                1,
            ),
            Field::CursorDelay | Field::CursorRamp => (
                if field == Field::CursorDelay {
                    editor.cursor_acceleration_delay_ms
                } else {
                    editor.cursor_acceleration_ramp_ms
                },
                EDITOR_CURSOR_MIN_TIME_MS,
                EDITOR_CURSOR_MAX_TIME_MS,
                EDITOR_CURSOR_TIME_STEP_MS,
            ),
            Field::CursorHorizontalStep => (
                u32::from(editor.cursor_horizontal_max_step),
                u32::from(EDITOR_CURSOR_MIN_HORIZONTAL_STEP),
                u32::from(EDITOR_CURSOR_MAX_HORIZONTAL_STEP),
                1,
            ),
            Field::CursorVerticalStep => (
                u32::from(editor.cursor_vertical_max_step),
                u32::from(EDITOR_CURSOR_MIN_VERTICAL_STEP),
                u32::from(
                    EDITOR_CURSOR_MAX_VERTICAL_STEP.min(editor.cursor_horizontal_max_step - 1),
                ),
                1,
            ),
            _ => {
                let Some(index) = phase_index else {
                    return false;
                };
                let timings = self
                    .app
                    .active_appearance()
                    .unwrap()
                    .animation_timings
                    .normalized();
                let profiles = [timings.page, timings.dialog, timings.menu];
                (
                    u32::from(profiles[index / 3][index % 3]),
                    u32::from(storage::MIN_ANIMATION_PHASE_MS),
                    u32::from(storage::MAX_ANIMATION_PHASE_MS),
                    1,
                )
            }
        };
        if field == Field::AnimationSpeed || phase_index.is_some() {
            if self
                .app
                .active_appearance()
                .unwrap()
                .motion_preference
                .reduced()
            {
                self.set_settings_error(i18n::msg!("settings-full-motion-required"));
                return true;
            }
        } else if !self.can_change_global_settings() {
            self.set_settings_error(i18n::msg!("settings-admin-required"));
            return true;
        }
        let title = if let Some(index) = phase_index {
            animation::fields(sections, self.app.active_appearance().unwrap()).phases[index]
                .label
                .clone()
        } else {
            self.to_settings_view_model()
                .and_then(|model| {
                    model
                        .cards
                        .into_iter()
                        .flat_map(|card| card.items)
                        .find(|item| item.field == field)
                        .map(|item| item.label)
                })
                .unwrap()
        };
        let mut input = ui::components::TextInput::new("settings.number.input");
        input.set_value(value.to_string());
        input.set_focused(true);
        input.set_selection_anchor(Some(0));
        self.pages.settings.profile_draft_revision = self.workspace_profile_revision();
        if let Some(state) = self.pages.settings.settings_state.as_mut() {
            state.form_interaction = Default::default();
            state.form_selected = 0;
            state.number_editor = Some(SettingsNumberEditorState {
                field,
                title,
                input,
                minimum,
                maximum,
                step,
                error: None,
                selected_index: 0,
            });
        }
        true
    }

    pub(super) fn apply_settings_number(&mut self) {
        use ui::SettingsField as Field;
        let editor = self
            .pages
            .settings
            .settings_state
            .as_ref()
            .unwrap()
            .number_editor
            .as_ref()
            .unwrap()
            .clone();
        let sections = self.pages.settings.model().sections;
        let value = match sections.number(editor.input.value(), editor.minimum, editor.maximum) {
            Ok(value) => value,
            Err(error) => {
                self.pages
                    .settings
                    .settings_state
                    .as_mut()
                    .unwrap()
                    .number_editor
                    .as_mut()
                    .unwrap()
                    .error = Some(error);
                return;
            }
        };
        let phase_index = sections.phase_index(editor.field);
        let saved = if editor.field == Field::AnimationSpeed || phase_index.is_some() {
            let mut appearance = self.app.active_appearance().unwrap().clone();
            if let Some(index) = phase_index {
                let phases = match index / 3 {
                    0 => &mut appearance.animation_timings.page,
                    1 => &mut appearance.animation_timings.dialog,
                    _ => &mut appearance.animation_timings.menu,
                };
                phases[index % 3] = value as u16;
            } else {
                appearance.animation_speed_percent = value as u16;
            }
            self.save_settings_appearance(appearance, settings_saved_field(editor.field))
        } else {
            let Some(storage) = self.storage_manager.clone() else {
                return;
            };
            let mut config = match storage.load_config() {
                Ok(config) => config,
                Err(error) => {
                    self.set_settings_error(i18n::msg!(
                        "settings-load-failed",
                        reason = error.to_string()
                    ));
                    return;
                }
            };
            match editor.field {
                Field::SystemLowAvailable
                | Field::SystemCriticalAvailable
                | Field::SystemLowPercentage
                | Field::SystemCriticalPercentage => {
                    use tundra_sdk::settings::Thresholds;
                    let status = &mut config.system_status;
                    let percent = matches!(
                        editor.field,
                        Field::SystemLowPercentage | Field::SystemCriticalPercentage
                    );
                    let current = if percent {
                        Thresholds {
                            low: status.low_percentage.into(),
                            critical: status.critical_percentage.into(),
                        }
                    } else {
                        Thresholds {
                            low: status.low_available_gib.into(),
                            critical: status.critical_available_gib.into(),
                        }
                    };
                    let Some(next) = sections.thresholds(editor.field, current, value) else {
                        return;
                    };
                    if percent {
                        status.low_percentage = next.low as u8;
                        status.critical_percentage = next.critical as u8;
                    } else {
                        status.low_available_gib = next.low as u16;
                        status.critical_available_gib = next.critical as u16;
                    }
                }
                Field::CursorDelay => config.editor.cursor_acceleration_delay_ms = value,
                Field::CursorRamp => config.editor.cursor_acceleration_ramp_ms = value,
                Field::CursorHorizontalStep => {
                    config.editor.cursor_horizontal_max_step = value as u8
                }
                Field::CursorVerticalStep => config.editor.cursor_vertical_max_step = value as u8,
                _ => unreachable!(),
            }
            self.save_settings_global_config(config, editor.field)
        };
        if saved {
            self.pages
                .settings
                .settings_state
                .as_mut()
                .unwrap()
                .number_editor = None;
        }
    }
}
