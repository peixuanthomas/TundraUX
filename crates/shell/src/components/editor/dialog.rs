use tundra_sdk::{
    Text,
    document::dialog::{Change, Context, Options},
    document::{
        commands::EditorMenuAction as Action,
        text::{LineEnding, TextEncoding},
    },
    management::ManagementField,
    msg,
};

const LANGUAGES: &[(&str, &str)] = &[
    ("Text", "file.txt"),
    ("Rust", "file.rs"),
    ("C", "file.c"),
    ("C++", "file.cpp"),
    ("JSON", "file.json"),
    ("Python", "file.py"),
    ("JavaScript", "file.js"),
    ("TypeScript", "file.ts"),
    ("Markdown", "file.md"),
    ("TOML", "file.toml"),
    ("YAML", "file.yaml"),
    ("HTML", "file.html"),
    ("CSS", "file.css"),
    ("Shell", "file.sh"),
];
const ENDINGS: &[(LineEnding, &str)] = &[
    (LineEnding::Lf, "LF"),
    (LineEnding::CrLf, "CRLF"),
    (LineEnding::Cr, "CR"),
];
const ENCODINGS: &[(TextEncoding, bool)] = &[
    (TextEncoding::Utf8, false),
    (TextEncoding::Utf8, true),
    (TextEncoding::Utf16Le, false),
    (TextEncoding::Utf16Be, false),
];

pub(crate) fn language_path(options: &Options) -> Option<&'static str> {
    let name = options.language?;
    LANGUAGES
        .iter()
        .find(|(language, _)| *language == name)
        .map(|&(_, path)| path)
}

pub(crate) fn line_ending_label(ending: LineEnding, mixed: bool) -> String {
    if mixed {
        return msg!("app-editor-mixed").render_current();
    }
    ENDINGS
        .iter()
        .find(|(kind, _)| *kind == ending)
        .unwrap()
        .1
        .to_owned()
}

pub(crate) fn language_label(options: &Options, extension: Option<&str>) -> String {
    language_name(options.language.or(extension).unwrap_or("Text"))
}

fn language_name(language: &str) -> String {
    match language {
        "Auto" => msg!("app-editor-language-auto").render_current(),
        "Text" => msg!("app-editor-language-text").render_current(),
        other => other.to_owned(),
    }
}

pub(crate) fn indent_label(options: &Options) -> String {
    indentation_name(options.tabs, options.width)
}

fn indentation_name(tabs: bool, count: usize) -> String {
    if tabs {
        msg!("app-editor-indent-tabs", count = count)
    } else {
        msg!("app-editor-indent-spaces", count = count)
    }
    .render_current()
}

fn indentation(value: &str) -> Option<(bool, usize)> {
    let (kind, width) = value.split_once(':')?;
    let tabs = match kind {
        "Tab" => true,
        "Space" => false,
        _ => return None,
    };
    let width = width.parse().ok()?;
    (1..=8).contains(&width).then_some((tabs, width))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Dialog {
    pub id: &'static str,
    action: Action,
    title: &'static str,
}

const DIALOGS: &[Dialog] = &[
    Dialog {
        id: "edit-goto",
        action: Action::GoToLine,
        title: "app-editor-go-to-line",
    },
    Dialog {
        id: "edit-file",
        action: Action::GoToFile,
        title: "app-editor-go-to-file",
    },
    Dialog {
        id: "edit-language",
        action: Action::Language,
        title: "app-editor-language",
    },
    Dialog {
        id: "edit-newline",
        action: Action::LineEnding,
        title: "app-editor-line-ending",
    },
    Dialog {
        id: "edit-encoding",
        action: Action::Encoding,
        title: "app-editor-encoding",
    },
    Dialog {
        id: "edit-indent",
        action: Action::Indentation,
        title: "app-editor-indentation",
    },
    Dialog {
        id: "edit-about",
        action: Action::About,
        title: "app-editor-about",
    },
];

impl Dialog {
    pub(crate) fn from_id(id: &str) -> Option<&'static Self> {
        DIALOGS.iter().find(|entry| entry.id == id)
    }

    pub(crate) fn open(action: Action, reading: bool) -> Option<&'static Self> {
        if reading && !matches!(action, Action::GoToFile | Action::About) {
            return None;
        }
        DIALOGS.iter().find(|entry| entry.action == action)
    }

    pub(crate) fn id(&self) -> &'static str {
        self.id
    }

    pub(crate) fn title(&self) -> String {
        msg!(self.title).render_current()
    }

    pub(crate) fn message(&self) -> String {
        match self.action {
            Action::GoToLine => msg!("app-editor-goto-help").render_current(),
            Action::About => msg!("app-editor-about-text").render_current(),
            _ => String::new(),
        }
    }

    pub(crate) fn dismiss_only(&self) -> bool {
        self.action == Action::About
    }

    pub(crate) fn is_file_list(&self) -> bool {
        self.action == Action::GoToFile
    }

    pub(crate) fn submit_label(&self) -> String {
        match self.action {
            Action::GoToLine | Action::GoToFile => self.title(),
            Action::About => msg!("app-editor-close").render_current(),
            _ => msg!("app-editor-apply").render_current(),
        }
    }

    pub(crate) fn is_choice(&self) -> bool {
        !matches!(self.action, Action::GoToLine | Action::About)
    }

    pub(crate) fn value_label(&self, value: &str) -> String {
        match self.action {
            Action::Language => language_name(value),
            Action::Indentation => indentation(value).map_or_else(
                || value.into(),
                |(tabs, width)| indentation_name(tabs, width),
            ),
            _ => value.into(),
        }
    }

    pub(crate) fn fields(&self, context: Context<'_>) -> Vec<ManagementField> {
        if self.dismiss_only() {
            return Vec::new();
        }
        let Context {
            options,
            position,
            files,
            ending,
            encoding,
        } = context;
        let (value, choices) = match self.action {
            Action::GoToLine => {
                let (line, column) = position().unwrap_or_default();
                (format!("{}:{}", line + 1, column + 1), vec![])
            }
            Action::GoToFile => {
                let files: Vec<_> = files().into_iter().map(|id| id.to_string()).collect();
                (files.first().cloned().unwrap_or_default(), files)
            }
            Action::Language => (
                options.language.unwrap_or("Auto").into(),
                std::iter::once("Auto")
                    .chain(LANGUAGES.iter().map(|(name, _)| *name))
                    .map(str::to_owned)
                    .collect(),
            ),
            Action::LineEnding => (
                ending(),
                ENDINGS.iter().map(|(_, name)| name.to_string()).collect(),
            ),
            Action::Encoding => (
                encoding.into(),
                ENCODINGS
                    .iter()
                    .map(|(kind, bom)| kind.label(*bom).into())
                    .collect(),
            ),
            Action::Indentation => (
                format!(
                    "{}:{}",
                    if options.tabs { "Tab" } else { "Space" },
                    options.width
                ),
                (1..=8)
                    .flat_map(|width| [format!("Space:{width}"), format!("Tab:{width}")])
                    .collect(),
            ),
            _ => Default::default(),
        };
        vec![ManagementField {
            id: "value".into(),
            label: self.title(),
            value,
            choices,
            ..Default::default()
        }]
    }

    pub(crate) fn submit(
        &self,
        options: &mut Options,
        value: &str,
    ) -> Result<Option<Change>, Text> {
        Ok(match self.action {
            Action::GoToLine => {
                let (line, column) = value.split_once(':').unwrap_or((value, "1"));
                let index = |v: &str| {
                    v.trim()
                        .parse::<usize>()
                        .ok()
                        .and_then(|n| n.checked_sub(1))
                };
                let (Some(line), Some(column)) = (index(line), index(column)) else {
                    return Err(msg!("app-editor-goto-help").into());
                };
                Some(Change::GoTo { line, column })
            }
            Action::GoToFile => value.parse().ok().map(Change::File),
            Action::Indentation => indentation(value).map(|(tabs, width)| {
                options.tabs = tabs;
                options.width = width;
                Change::Options
            }),
            Action::Language => {
                options.language = LANGUAGES
                    .iter()
                    .find(|(name, _)| *name == value)
                    .map(|&(name, _)| name);
                Some(Change::Options)
            }
            Action::LineEnding => ENDINGS
                .iter()
                .find(|(_, name)| *name == value)
                .map(|&(kind, _)| Change::Ending(kind)),
            Action::Encoding => ENCODINGS
                .iter()
                .find(|(encoding, bom)| encoding.label(*bom) == value)
                .map(|&(encoding, bom)| Change::Encoding(encoding, bom)),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locations_use_one_based_input_and_reject_incomplete_coordinates() {
        let go = Dialog::open(Action::GoToLine, false).unwrap();
        let mut options = Options::default();
        for (input, line, column) in [("9", 8, 0), (" 2 : 3 ", 1, 2)] {
            assert_eq!(
                go.submit(&mut options, input).unwrap(),
                Some(Change::GoTo { line, column })
            );
        }
        for invalid in ["", "0", "1:", "1:0", "2:4:8", "-1", "λ"] {
            assert!(go.submit(&mut options, invalid).is_err());
        }
        assert!(Dialog::open(Action::GoToLine, true).is_none());
        let files = Dialog::open(Action::GoToFile, true).unwrap();
        assert_eq!(
            files.submit(&mut options, "12").unwrap(),
            Some(Change::File(12))
        );
        assert_eq!(files.submit(&mut options, "12: a:文档 *").unwrap(), None);
    }

    #[test]
    fn every_offered_choice_round_trips_without_translating_the_value() {
        for code in ["en-US", "zh-CN"] {
            super::super::RESOURCES
                .with_language(code, || {
                    let mut options = Options::default();
                    for dialog in DIALOGS {
                        assert_eq!(Dialog::from_id(dialog.id).unwrap().action, dialog.action);
                        assert!(!dialog.title().contains("app-editor-"));
                        let fields = dialog.fields(Context {
                            options: &options,
                            position: &|| None,
                            files: &|| vec![304, 17],
                            ending: &|| "LF".into(),
                            encoding: "UTF-8",
                        });
                        assert_eq!(fields.is_empty(), dialog.dismiss_only());
                        for value in fields.into_iter().flat_map(|field| field.choices) {
                            let label = dialog.value_label(&value);
                            assert!(!label.contains("app-editor-"));
                            match dialog.submit(&mut options, &value).unwrap().unwrap() {
                                Change::File(id) => assert_eq!(id.to_string(), value),
                                Change::Options if dialog.action == Action::Language => {
                                    assert_eq!(language_path(&options).is_none(), value == "Auto");
                                    assert_eq!(
                                        options.language,
                                        (value != "Auto").then_some(value.as_str())
                                    );
                                }
                                Change::Options => {
                                    assert_eq!(indent_label(&options), label)
                                }
                                Change::Ending(ending) => {
                                    assert_eq!(line_ending_label(ending, false), value)
                                }
                                Change::Encoding(encoding, bom) => {
                                    assert_eq!(encoding.label(bom), value)
                                }
                                other => panic!("unexpected choice {other:?}"),
                            }
                        }
                    }
                    assert_eq!(language_path(&options), Some("file.sh"));
                })
                .unwrap();
        }
    }
}
