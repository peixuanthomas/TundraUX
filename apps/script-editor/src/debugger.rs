use super::ScriptEditor;
use std::path::Path;
use tundra_sdk::document::{
    script::{ScriptBreakpoint, ScriptEvent, ScriptEventKind, ScriptStatus},
    text::SourceLineChange,
};

impl ScriptEditor {
    pub(super) fn begin(&mut self, debugging: bool) {
        self.state.session_id = self.state.session_id.wrapping_add(1).max(1);
        self.state.stop_id = 0;
        self.state.debugging = debugging;
        self.state.status = ScriptStatus::Starting;
        self.state.location = None;
        self.state.variables.clear();
        self.state.stack.clear();
        self.state.expression_log.clear();
        self.state.exit_code = None;
        self.state.error = None;
        for breakpoint in &mut self.state.breakpoints {
            breakpoint.verified = false;
            breakpoint.rejected = false;
        }
    }

    pub(super) fn toggle_breakpoint(&mut self, path: &Path, line: usize) {
        let line = line.max(1);
        if let Some(index) = self
            .state
            .breakpoints
            .iter()
            .position(|bp| bp.path == path && bp.line == line)
        {
            self.state.breakpoints.remove(index);
        } else {
            self.state.breakpoints.push(ScriptBreakpoint {
                path: path.to_owned(),
                line,
                enabled: true,
                verified: false,
                rejected: false,
            });
            self.state
                .breakpoints
                .sort_by(|a, b| (&a.path, a.line).cmp(&(&b.path, b.line)));
        }
    }

    pub(super) fn apply(&mut self, event: ScriptEvent) -> bool {
        match event.kind {
            ScriptEventKind::Started | ScriptEventKind::Continued => {
                self.state.status = ScriptStatus::Running;
                self.state.location = None;
            }
            ScriptEventKind::Stopped(location) => {
                self.state.status = ScriptStatus::Paused;
                self.state.stop_id = event.stop_id;
                self.state.location = Some(location);
            }
            ScriptEventKind::Inspected { variables, stack }
                if self.state.status == ScriptStatus::Paused
                    && event.stop_id == self.state.stop_id =>
            {
                self.state.variables = variables;
                self.state.stack = stack;
            }
            ScriptEventKind::Expression(value)
                if self.state.status == ScriptStatus::Paused
                    && event.stop_id == self.state.stop_id =>
            {
                self.state.expression_log.push(value)
            }
            ScriptEventKind::Finished(code) => {
                self.state.status = ScriptStatus::Finished;
                self.state.exit_code = Some(code);
                self.state.location = None;
            }
            ScriptEventKind::Failed(error) => {
                self.state.status = ScriptStatus::Failed;
                self.state.error = Some(error);
                self.state.location = None;
            }
            _ => return false,
        }
        true
    }

    pub(super) fn remap_breakpoints(&mut self, path: &Path, changes: &[SourceLineChange]) {
        for change in changes {
            self.state.breakpoints.retain_mut(|bp| {
                if bp.path != path {
                    return true;
                }
                let Some(line) = change.remap_line(bp.line) else {
                    return false;
                };
                bp.line = line;
                bp.verified = false;
                bp.rejected = false;
                true
            });
        }
        self.state
            .breakpoints
            .sort_by(|a, b| (&a.path, a.line).cmp(&(&b.path, b.line)));
        self.state.breakpoints.dedup_by(|later, earlier| {
            if later.path != earlier.path || later.line != earlier.line {
                return false;
            }
            earlier.enabled |= later.enabled;
            true
        });
    }
}
