//! Search choices, replacement previews and revision checks for both editor modes.
use std::ops::Range;
use tundra_sdk::{
    document::{
        commands::EditorMenuAction,
        search::{
            PreviewTarget, Query, Replacement, ReplacementPreview, Rules, SearchOptions, Status,
        },
    },
    management::ManagementField as Field,
    msg,
};

pub(super) const RULES: Rules = Rules {
    status,
    initial_query,
    fields,
    help,
    read,
    option,
    inline_target,
    background_preview,
    preview,
};

fn option(field: &str, value: &str) -> Option<&'static str> {
    match (field, value) {
        ("scope", "all") => Some("app-editor-search-all"),
        ("scope", "current") => Some("app-editor-search-current"),
        _ => None,
    }
}

fn initial_query(selection: Option<String>) -> Option<String> {
    selection.filter(|s| !s.contains(['\r', '\n']))
}

fn fields(replace: bool, selected: &str, remembered: &[Field]) -> Vec<Field> {
    let mut fields = Vec::new();
    for (id, default) in [
        ("text", selected),
        ("regex", "false"),
        ("case_sensitive", "true"),
        ("whole_word", "false"),
        ("backwards", "false"),
        ("replacement", ""),
    ] {
        if id == "replacement" && !replace {
            break;
        }
        fields.push(Field {
            id: id.into(),
            label: msg!(format!("app-editor-search-{id}")).render_current(),
            value: remembered
                .iter()
                .find(|f| f.id == id)
                .map_or_else(|| default.into(), |f| f.value.clone()),
            choices: if matches!(id, "text" | "replacement") {
                Vec::new()
            } else {
                vec!["false".into(), "true".into()]
            },
            ..Field::default()
        });
    }
    if replace {
        fields.push(Field {
            id: "scope".into(),
            label: msg!("app-editor-search-scope").render_current(),
            value: "all".into(),
            choices: vec!["all".into(), "current".into()],
            ..Field::default()
        });
    }
    fields
}

fn status(status: Status) -> tundra_sdk::Text {
    match status {
        Status::Searching => msg!("app-editor-search-working"),
        Status::Matches { current, count } => msg!(
            "app-editor-search-count",
            next_key = EditorMenuAction::FindNext.shortcut_label().unwrap(),
            previous_key = EditorMenuAction::FindPrevious.shortcut_label().unwrap(),
            current = current,
            count = count
        ),
        Status::NoMatch => msg!("app-editor-config-not-found"),
        Status::PreviewLimit => msg!("app-editor-search-preview-limit"),
    }
    .into()
}

fn help() -> String {
    msg!(
        "app-editor-search-help",
        next_key = EditorMenuAction::FindNext.shortcut_label().unwrap(),
        previous_key = EditorMenuAction::FindPrevious.shortcut_label().unwrap()
    )
    .render_current()
}

fn read(fields: &[Field]) -> Query {
    let value = |id: &str| {
        fields
            .iter()
            .find(|f| f.id == id)
            .map_or("", |f| f.value.as_str())
    };
    Query {
        text: value("text").into(),
        options: SearchOptions {
            regex: value("regex") == "true",
            case_sensitive: value("case_sensitive") != "false",
            whole_word: value("whole_word") == "true",
        },
        backwards: value("backwards") == "true",
        current: value("scope") == "current",
        replacement: value("replacement").into(),
    }
}

fn inline_target(
    all: bool,
    selection: Option<Range<usize>>,
    cursor: usize,
) -> Option<PreviewTarget> {
    (!all).then_some(PreviewTarget {
        selection,
        cursor,
        backwards: false,
    })
}

fn background_preview(bytes: usize) -> bool {
    bytes > 64 * 1024
}

fn preview(replacements: &[Replacement]) -> Result<ReplacementPreview<'_>, tundra_sdk::Text> {
    if replacements.is_empty() {
        return Err(msg!("app-editor-config-not-found").into());
    }
    let shown = replacements.len().min(40);
    Ok(ReplacementPreview {
        summary: msg!(
            "app-editor-search-preview-count",
            count = replacements.len()
        )
        .into(),
        edits: &replacements[..shown],
        notice: (replacements.len() > shown)
            .then(|| msg!("app-editor-search-preview-truncated", count = shown).into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_count_uses_the_same_keys_as_the_help() {
        let count = status(Status::Matches {
            current: 2,
            count: 5,
        });
        for lang in ["en-US", "zh-CN"] {
            crate::RESOURCES
                .with_language(lang, || {
                    let summary = count.render_current();
                    assert!(summary.contains("2 / 5"));
                    for key in [EditorMenuAction::FindNext, EditorMenuAction::FindPrevious] {
                        let label = key.shortcut_label().unwrap();
                        assert!(summary.contains(&label) && help().contains(&label));
                    }
                })
                .unwrap();
        }
    }

    #[test]
    fn the_same_fields_select_an_individual_match_in_either_language() {
        for lang in ["en-US", "zh-CN"] {
            crate::RESOURCES
                .with_language(lang, || {
                    let mut form = fields(true, "needle", &[]);
                    assert_eq!(form.len(), 7);
                    assert!(
                        form.iter()
                            .all(|field| !field.label.contains("app-editor-"))
                    );
                    let default = read(&form);
                    assert_eq!(default.text, "needle");
                    assert_eq!(default.options, SearchOptions::default());
                    assert!(default.target(None, 3).is_none());
                    form[1].value = "true".into();
                    form[4].value = "true".into();
                    form[5].value = "new".into();
                    form[6].value = form[6].choices[1].clone();
                    let query = read(&form);
                    assert!(query.options.regex);
                    assert_eq!(query.replacement, "new");
                    let target = query.target(Some(1..3), 3).unwrap();
                    assert!(target.backwards);
                    assert_eq!(target.selection, Some(1..3));
                    let find = fields(false, "other", &form);
                    assert_eq!(find.len(), 5);
                    assert_eq!(find[0].value, "needle");
                    assert!(!help().contains("app-editor-"));
                })
                .unwrap();
        }
    }

    #[test]
    fn changing_language_cannot_turn_current_match_into_replace_all() {
        let mut form = crate::RESOURCES
            .with_language("en-US", || fields(true, "a", &[]))
            .unwrap();
        form[6].value = form[6].choices[1].clone();
        crate::RESOURCES
            .with_language("zh-CN", || {
                assert!(read(&form).target(None, 2).is_some());
                assert_eq!(
                    option("scope", &form[6].value),
                    Some("app-editor-search-current")
                );
            })
            .unwrap();
    }

    #[test]
    fn replacements_must_match_the_open_document_and_revision() {
        let preview = tundra_sdk::document::search::Preview::new(2, 5, ());
        assert!(preview.current(2, Some(5)));
        assert!(!preview.current(2, None));
        assert!(!preview.current(1, Some(5)));
        assert!(!preview.current(2, Some(6)));
        assert!(!background_preview(64 * 1024));
        assert!(background_preview(64 * 1024 + 1));
    }

    #[test]
    fn inline_search_actions_keep_their_direction_and_scope() {
        assert_eq!(initial_query(Some("a\nb".into())), None);
        assert!(inline_target(true, None, 2).is_none());
        assert_eq!(
            inline_target(false, Some(1..5), 2).unwrap().selection,
            Some(1..5)
        );
    }

    #[test]
    fn preview_borrows_a_sample_without_shortening_the_actual_replacements() {
        let edits = vec![
            Replacement {
                range: 3..4,
                original: "文".repeat(120),
                replacement: "changed".into()
            };
            41
        ];
        crate::RESOURCES
            .with_language("en-US", || {
                assert!(preview(&[]).is_err());
                let request = preview(&edits).unwrap();
                assert!(request.summary.render_current().contains("41"));
                assert!(request.notice.unwrap().render_current().contains("40"));
                assert_eq!(request.edits, &edits[..40]);
                assert_eq!(edits[40].original.chars().count(), 120);
                assert!(preview(&edits[..40]).unwrap().notice.is_none());
            })
            .unwrap();
    }
}
