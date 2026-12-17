use super::*;
use tundra_sdk::settings::{Animation, Sections};

pub(super) fn fields(sections: &dyn Sections, appearance: &storage::AppearanceConfig) -> Animation {
    let timings = appearance.animation_timings.normalized();
    sections.animation(
        !appearance.motion_preference.reduced(),
        [timings.page, timings.dialog, timings.menu],
    )
}

fn editor(
    sections: &dyn Sections,
    appearance: &storage::AppearanceConfig,
) -> SettingsAnimationEditorState {
    use ui::components::{FormAction, FormButton, FormControl, FormDialog, FormField};
    let form_fields = fields(sections, appearance);
    let fields = form_fields
        .phases
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            let mut field = FormField::text(format!("phase-{index}"), item.label, item.value);
            field.control = FormControl::Number {
                minimum: storage::MIN_ANIMATION_PHASE_MS.into(),
                maximum: storage::MAX_ANIMATION_PHASE_MS.into(),
                step: 1,
            };
            if super::view::launch_locked(item.field) {
                field.label = format!("{} · {}", field.label, i18n::tr!("launch-locked"));
                field.disabled = true;
            } else {
                field.disabled = !item.enabled;
            }
            field
        })
        .collect();
    let mut form = FormDialog::new("settings.animation", form_fields.title, fields);
    form.columns = 3;
    form.submit_label = Some(i18n::tr!("settings-save"));
    form.cancel_label = Some(i18n::tr!("settings-cancel"));
    form.buttons = form.actions();
    form.buttons.insert(
        0,
        FormButton::new(
            "reset",
            form_fields.reset_label,
            FormAction::Custom("reset".into()),
        ),
    );
    SettingsAnimationEditorState {
        form,
        reset_speed: false,
    }
}

impl ShellSession {
    pub(super) fn open_settings_animation(&mut self) {
        self.begin_workspace_draft();
        let editor = editor(
            self.pages.settings.model().sections,
            self.app.active_appearance().unwrap(),
        );
        self.pages.settings.profile_draft_revision = self.workspace_profile_revision();
        if let Some(state) = self.pages.settings.settings_state.as_mut() {
            state.animation_editor = Some(editor);
        }
    }

    pub(super) fn reset_settings_animation_draft(&mut self) {
        let mut appearance = self.app.active_appearance().unwrap().clone();
        let defaults = storage::AnimationTimingsConfig::default();
        if !storage::fields::locked("appearance.animation_timings.page") {
            appearance.animation_timings.page = defaults.page;
        }
        if !storage::fields::locked("appearance.animation_timings.dialog") {
            appearance.animation_timings.dialog = defaults.dialog;
        }
        if !storage::fields::locked("appearance.animation_timings.menu") {
            appearance.animation_timings.menu = defaults.menu;
        }
        let mut editor = editor(self.pages.settings.model().sections, &appearance);
        editor.reset_speed = true;
        self.pages.settings.profile_draft_revision = self.workspace_profile_revision();
        self.pages
            .settings
            .settings_state
            .as_mut()
            .unwrap()
            .animation_editor = Some(editor);
    }

    pub(super) fn apply_settings_animation(&mut self) {
        let mut appearance = self.app.active_appearance().unwrap().clone();
        let sections = self.pages.settings.model().sections;
        let editor = self
            .pages
            .settings
            .settings_state
            .as_ref()
            .unwrap()
            .animation_editor
            .as_ref()
            .unwrap();
        let values = sections.animation_values(
            std::array::from_fn(|index| editor.form.fields[index].value.as_str()),
            storage::MIN_ANIMATION_PHASE_MS,
            storage::MAX_ANIMATION_PHASE_MS,
        );
        let [page, dialog, menu] = match values {
            Ok(values) => values,
            Err((index, error)) => {
                let editor = self
                    .pages
                    .settings
                    .settings_state
                    .as_mut()
                    .unwrap()
                    .animation_editor
                    .as_mut()
                    .unwrap();
                editor.form.selected = index;
                editor.form.message = error.render_current();
                return;
            }
        };
        appearance.animation_timings.page = page;
        appearance.animation_timings.dialog = dialog;
        appearance.animation_timings.menu = menu;
        if editor.reset_speed {
            appearance.animation_speed_percent = storage::DEFAULT_ANIMATION_SPEED_PERCENT;
        }
        if self.save_settings_appearance(
            appearance,
            settings_saved_field(ui::SettingsField::AnimationAdvanced),
        ) {
            self.pages
                .settings
                .settings_state
                .as_mut()
                .unwrap()
                .animation_editor = None;
        }
    }
}
