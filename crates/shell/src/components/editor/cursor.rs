use tundra_sdk::document::cursor::{Action, Form, FormAction, FormField, Preferences, Value};
use tundra_sdk::{Text, help::Key, msg, settings::Field};

const TOGGLE: Key = Key::letter('t');
const RESTORE: Key = Key::letter('r');
pub(super) const SAVE: Key = Key::Ctrl('s');
pub(super) const CANCEL: Key = Key::Escape;

pub(crate) fn form(preferences: Preferences, editable: bool) -> Form {
    let mut fields = vec![FormField {
        id: "enabled",
        label: msg!("app-editor-cursor-acceleration").into(),
        shortcut: Some(TOGGLE),
        value: Value::Enabled(preferences.enabled),
    }];
    fields.extend(
        [
            ("delay", Field::CursorDelay, msg!("app-editor-cursor-delay")),
            ("ramp", Field::CursorRamp, msg!("app-editor-cursor-ramp")),
            (
                "horizontal",
                Field::CursorHorizontalStep,
                msg!("app-editor-cursor-horizontal"),
            ),
            (
                "vertical",
                Field::CursorVerticalStep,
                msg!("app-editor-cursor-vertical"),
            ),
        ]
        .into_iter()
        .map(|(id, preference, label)| {
            let (value, minimum, maximum, step) = preferences.number(preference).unwrap();
            let display: Text = match preference {
                Field::CursorDelay | Field::CursorRamp => {
                    msg!("app-editor-cursor-milliseconds", count = value).into()
                }
                Field::CursorHorizontalStep => {
                    msg!("app-editor-cursor-cells", count = value).into()
                }
                _ => msg!("app-editor-cursor-lines", count = value).into(),
            };
            FormField {
                id,
                label: label.into(),
                shortcut: None,
                value: Value::Number {
                    preference,
                    value,
                    limits: (minimum, maximum, step),
                    display,
                },
            }
        }),
    );
    Form {
        title: msg!("app-editor-cursor-settings").into(),
        message: if editable {
            msg!("app-editor-cursor-explanation").into()
        } else {
            msg!("app-editor-cursor-read-only").into()
        },
        editable,
        fields,
        actions: vec![
            FormAction {
                id: "restore",
                label: msg!("app-editor-cursor-reset").into(),
                shortcut: RESTORE,
                action: Action::RestoreDefaults,
            },
            FormAction {
                id: "save",
                label: msg!("app-editor-cursor-save").into(),
                shortcut: SAVE,
                action: Action::Save,
            },
            FormAction {
                id: "cancel",
                label: msg!("app-editor-cursor-cancel").into(),
                shortcut: CANCEL,
                action: Action::Cancel,
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_form_declares_its_fields_shortcuts_and_localized_units() {
        let preferences = Preferences {
            enabled: true,
            delay_ms: 750,
            ramp_ms: 1_250,
            horizontal: 8,
            vertical: 3,
        };
        for (language, title, unit) in [
            ("en-US", "Editor Settings", "8 cells"),
            ("zh-CN", "编辑器设置", "8 格"),
        ] {
            super::super::RESOURCES
                .with_language(language, || {
                    let read_only = form(preferences, false);
                    assert!(!read_only.editable);
                    assert_eq!(read_only.title.render_current(), title);
                    assert_eq!(
                        read_only
                            .fields
                            .iter()
                            .map(|field| field.id)
                            .collect::<Vec<_>>(),
                        ["enabled", "delay", "ramp", "horizontal", "vertical"]
                    );
                    assert_eq!(read_only.fields[0].shortcut, Some(Key::letter('t')));
                    assert!(matches!(
                        &read_only.fields[3].value,
                        Value::Number { preference: Field::CursorHorizontalStep, display, .. }
                            if display.render_current() == unit
                    ));
                    assert_eq!(
                        read_only
                            .actions
                            .iter()
                            .map(|action| (action.id, action.shortcut))
                            .collect::<Vec<_>>(),
                        [
                            ("restore", Key::letter('r')),
                            ("save", Key::Ctrl('s')),
                            ("cancel", Key::Escape)
                        ]
                    );
                    assert!(form(preferences, true).editable);
                })
                .unwrap();
        }
    }
}
