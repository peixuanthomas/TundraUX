use std::collections::BTreeSet;
use std::sync::Arc;

use ratatui::layout::Rect;
use tundra_sdk::document::script::{ScriptActions, ScriptState, ScriptVariable};

use crate::components::TextInput;
use crate::{CommandLineTerminalSnapshot, EditorViewModel};

mod layout;
mod render;
pub use layout::*;
pub use render::*;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ScriptPane {
    #[default]
    Source,
    Output,
    Variables,
    Stack,
    Expression,
    Breakpoints,
}

impl ScriptPane {
    pub const ALL: [Self; 6] = [
        Self::Source,
        Self::Output,
        Self::Variables,
        Self::Stack,
        Self::Expression,
        Self::Breakpoints,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|pane| *pane == self).unwrap()
    }

    pub fn next(self, reverse: bool) -> Self {
        Self::ALL[(self.index() + if reverse { 5 } else { 1 }) % Self::ALL.len()]
    }

    pub fn title(self) -> String {
        i18n::tr!(match self {
            Self::Source => "script-source",
            Self::Output => "script-output",
            Self::Variables => "script-variables",
            Self::Stack => "script-stack",
            Self::Expression => "script-expression",
            Self::Breakpoints => "script-breakpoints",
        })
    }
}

pub use tundra_sdk::document::script::ScriptAction;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptVariableRow {
    pub key: String,
    pub depth: usize,
    pub variable: ScriptVariable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptViewModel {
    pub editor: EditorViewModel,
    pub state: ScriptState,
    pub actions: ScriptActions,
    pub output: Option<Arc<CommandLineTerminalSnapshot>>,
    pub output_clipboard: crate::TerminalClipboardView,
    pub expression: TextInput,
    pub focus: ScriptPane,
    pub detail: ScriptPane,
    pub detail_expansion: Option<u16>,
    pub selected_variable: usize,
    pub selected_stack: usize,
    pub selected_breakpoint: usize,
    pub scrolls: [usize; 6],
    pub expanded_variables: BTreeSet<String>,
    pub selected_action: Option<ScriptAction>,
}

impl ScriptViewModel {
    pub fn new(editor: EditorViewModel, state: ScriptState) -> Self {
        Self {
            editor,
            state,
            actions: ScriptActions::default(),
            output: None,
            output_clipboard: crate::TerminalClipboardView::default(),
            expression: TextInput::new("script.expression.input").with_horizontal_scroll(true),
            focus: ScriptPane::Source,
            detail: ScriptPane::Output,
            detail_expansion: None,
            selected_variable: 0,
            selected_stack: 0,
            selected_breakpoint: 0,
            scrolls: [0; 6],
            expanded_variables: BTreeSet::new(),
            selected_action: None,
        }
    }

    pub fn variable_rows(&self) -> Vec<ScriptVariableRow> {
        fn append(
            variables: &[ScriptVariable],
            parent: &str,
            depth: usize,
            expanded: &BTreeSet<String>,
            rows: &mut Vec<ScriptVariableRow>,
        ) {
            for (index, variable) in variables.iter().enumerate() {
                let key = format!("{parent}/{index}:{}", variable.name);
                rows.push(ScriptVariableRow {
                    key: key.clone(),
                    depth,
                    variable: variable.clone(),
                });
                if expanded.contains(&key) {
                    append(&variable.children, &key, depth + 1, expanded, rows);
                }
            }
        }
        let mut rows = Vec::new();
        append(
            &self.state.variables,
            "",
            0,
            &self.expanded_variables,
            &mut rows,
        );
        rows
    }

    pub fn action_enabled(&self, action: ScriptAction) -> bool {
        self.actions.allows(action, self.expression.value())
    }

    pub fn actions_for(&self, pane: ScriptPane) -> &'static [ScriptAction] {
        match pane {
            ScriptPane::Output => self.actions.primary.actions,
            ScriptPane::Expression => self.actions.expression.actions,
            ScriptPane::Variables => self.actions.variables.actions,
            ScriptPane::Breakpoints => self.actions.breakpoints.actions,
            ScriptPane::Source | ScriptPane::Stack => &[],
        }
    }

    pub fn decorated_editor(&self) -> EditorViewModel {
        let mut editor = self.editor.clone();
        if self.focus != ScriptPane::Source {
            editor.cursor = None;
        }
        editor.script_available = true;
        editor.script_settings_available = self.action_enabled(ScriptAction::Settings);
        editor.script_breakpoints = Some(
            self.state
                .breakpoints
                .iter()
                .filter(|point| {
                    editor
                        .path_hint
                        .as_deref()
                        .is_some_and(|path| std::path::Path::new(path) == point.path)
                })
                .map(|point| crate::EditorScriptBreakpoint {
                    line: point.line,
                    enabled: point.enabled,
                    verified: point.verified,
                    rejected: point.rejected,
                })
                .collect::<Vec<_>>()
                .into(),
        );
        editor.script_execution_line = self.state.location.as_ref().and_then(|location| {
            editor
                .path_hint
                .as_deref()
                .filter(|path| std::path::Path::new(path) == location.path)
                .map(|_| location.line)
        });
        editor
    }
}

pub fn script_editor_area(area: Rect, actions: ScriptActions) -> Rect {
    script_editor_area_with_state(area, actions, false, ScriptPane::Output, None)
}

pub fn script_editor_area_with_state(
    area: Rect,
    actions: ScriptActions,
    dirty: bool,
    detail: ScriptPane,
    detail_expansion: Option<u16>,
) -> Rect {
    let action_height = primary_action_bar(actions, dirty).height(area.width);
    workspace_areas(area, action_height, detail, detail_expansion).0
}
