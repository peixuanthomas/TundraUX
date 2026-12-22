//! Review, validation and recovery for a private configuration document.
use std::path::{Path, PathBuf};
use tundra_sdk::document::{
    commands::EditorConfigAction as Action,
    config::{ConfigCheck, ConfigDocument, ConfigDraft},
};
use tundra_sdk::management::{ManagementField as Field, Values};
use tundra_sdk::{Text, msg};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    pub path: Option<PathBuf>,
    pub document: Option<ConfigDocument>,
    pub draft: Option<ConfigDraft>,
    pub properties: Values,
    pub service: Option<String>,
    pub scope: String,
    pub compare_path: Option<String>,
    pub restore_id: Option<String>,
    pub restore_text: Option<String>,
    pub restore_removes: bool,
    pub checked_content: Option<String>,
    pub check: ConfigCheck,
}

pub enum Effect {
    Form(&'static str, String, Vec<Field>),
    Request(&'static str, Values),
    Open(PathBuf),
    Logs(String, String),
    Replace(String),
    Preview,
    Status(Text),
}

pub fn title(action: &str) -> String {
    let command = match action {
        "menu" => Action::Menu,
        "open" => Action::Open,
        "preview" => Action::Preview,
        "check" => Action::Check,
        "properties" => Action::Properties,
        "history" => Action::History,
        "reload" => Action::Reload,
        "logs" => Action::Logs,
        _ => return msg!(format!("app-editor-config-{action}")).render_current(),
    };
    msg!(command.label()).render_current()
}

pub fn submit_label(action: &str) -> String {
    title(match action {
        "open" => "submit-open",
        "preview" => "check",
        "check" => "apply",
        "history" => "restore",
        "conflict" => "rebase",
        "properties" => "preview",
        "result" => "continue",
        other => other,
    })
}

const MENU: &[Action] = &[
    Action::Preview,
    Action::Check,
    Action::Properties,
    Action::History,
    Action::Reload,
    Action::Logs,
    Action::Open,
];

fn field(id: &str, label: &str, value: String) -> Field {
    Field {
        id: id.into(),
        label: title(label),
        value,
        required: true,
        ..Default::default()
    }
}

fn choice(id: &str, label: &str, choices: Vec<String>) -> Field {
    Field {
        id: id.into(),
        label: label.to_owned(),
        value: choices[0].clone(),
        choices,
        ..Default::default()
    }
}

fn toggle(id: &str, label: &str) -> Field {
    choice(id, &title(label), vec!["false".into(), "true".into()])
}

fn properties(document: &ConfigDocument) -> [(&'static str, &'static str, String); 3] {
    [
        ("uid", "uid", document.uid.to_string()),
        ("gid", "gid", document.gid.to_string()),
        ("mode", "permissions", format!("{:04o}", document.mode)),
    ]
}

fn difference(before: &str, after: &str) -> String {
    if before == after {
        return msg!("app-editor-config-no-content-change").render_current();
    }
    let a = before.split_inclusive('\n').collect::<Vec<_>>();
    let b = after.split_inclusive('\n').collect::<Vec<_>>();
    let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let suffix = a[prefix..]
        .iter()
        .rev()
        .zip(b[prefix..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let mut text = format!(
        "--- {}\n+++ {}\n@@ {} @@\n",
        msg!("app-editor-config-original").render_current(),
        msg!("app-editor-config-candidate").render_current(),
        prefix + 1
    );
    for (mark, lines) in [
        ('-', &a[prefix..a.len() - suffix]),
        ('+', &b[prefix..b.len() - suffix]),
    ] {
        for line in lines {
            if text.len() + line.len() + 1 > 64 * 1024 {
                text.push_str(&msg!("app-editor-config-diff-truncated").render_current());
                return text;
            }
            text.push(mark);
            text.push_str(line);
            if !line.ends_with('\n') {
                text.push_str(&format!(
                    "\n\\ {}\n",
                    msg!("app-editor-config-no-newline").render_current()
                ));
            }
        }
    }
    text
}

impl State {
    pub fn open(path: PathBuf) -> Self {
        Self {
            path: Some(path),
            scope: "system".into(),
            ..Default::default()
        }
    }

    pub fn from_draft(draft: ConfigDraft) -> Self {
        let mut state = Self::open(draft.path.clone());
        state.draft = Some(draft);
        state
    }

    pub fn save_as(path: PathBuf, content: String) -> Self {
        Self::from_draft(ConfigDraft {
            path,
            content,
            validator: "auto".into(),
            service: None,
            scope: "system".into(),
            expected_content: None,
        })
    }

    pub fn from_fields(mut values: Values) -> Option<Self> {
        let path = PathBuf::from(values.remove("path")?);
        let mut state = Self::open(path.clone());
        state.service = values.remove("service");
        state.compare_path = values.remove("compare_path");
        if let Some(scope) = values.remove("scope") {
            state.scope = scope;
        }
        let validator = values.remove("validator");
        if let Some(content) = values.remove("content") {
            state.draft = Some(ConfigDraft {
                path,
                content,
                validator: validator.clone().unwrap_or_else(|| "auto".into()),
                service: state.service.clone(),
                scope: state.scope.clone(),
                expected_content: values.remove("expected_content"),
            });
        }
        if let Some(validator) = validator {
            state.properties.insert("validator".into(), validator);
        }
        Some(state)
    }

    pub fn active(&self) -> bool {
        self.path.is_some()
    }

    pub fn check_document_change(&self) -> Result<(), Text> {
        Self::require_finished(self.active())
    }

    pub fn save_action(&self, target: &Path) -> Option<Action> {
        (self.path.as_deref() == Some(target)).then_some(Action::Preview)
    }

    fn require_finished(blocked: bool) -> Result<(), Text> {
        if blocked {
            return Err(msg!("app-editor-config-finish-document").into());
        }
        Ok(())
    }

    pub fn check_open(&self, replacing_busy_document: bool) -> Result<(), Text> {
        Self::require_finished(replacing_busy_document)?;
        if !self.path.as_ref().is_some_and(|path| path.is_absolute()) {
            return Err(msg!("app-editor-config-absolute-path").into());
        }
        Ok(())
    }

    pub fn activate(&self, action: Action) -> Option<Effect> {
        use Effect::*;
        let action = if action == Action::Menu && self.path.is_none() {
            Action::Open
        } else {
            action
        };
        Some(match action {
            Action::Menu => {
                let choices = MENU
                    .iter()
                    .map(|action| msg!(action.label()).render_current())
                    .collect();
                Form("menu", String::new(), vec![choice("action", "", choices)])
            }
            Action::Open => {
                let path = self
                    .path
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                Form(
                    "open",
                    title("open-help"),
                    vec![field("path", "path", path)],
                )
            }
            Action::Preview => Preview,
            Action::Check => Request("check", Values::new()),
            Action::Properties => {
                let fields = properties(self.document.as_ref()?)
                    .into_iter()
                    .map(|(id, label, default)| {
                        field(
                            id,
                            label,
                            self.properties.get(id).cloned().unwrap_or(default),
                        )
                    })
                    .collect();
                Form("properties", title("properties-help"), fields)
            }
            Action::History => Request("history", Values::new()),
            Action::Reload
                if self
                    .document
                    .as_ref()
                    .is_some_and(|doc| doc.validator == "systemd") =>
            {
                Form(
                    "reload",
                    title("reload-definitions"),
                    vec![toggle("reload_service", "reload-service")],
                )
            }
            Action::Reload => Request("reload", Values::new()),
            Action::Logs => match &self.service {
                Some(unit) => Logs(unit.clone(), self.scope.clone()),
                None => Status(msg!("app-editor-config-no-service").into()),
            },
        })
    }

    pub fn result(&self, message: String) -> Effect {
        let mut fields = Vec::new();
        if self.document.is_some() {
            let mut choices = vec![title("continue"), title("history")];
            if self.service.is_some() {
                choices.extend([title("logs"), title("reload")]);
            }
            fields.push(choice("next", &title("next"), choices));
        }
        Effect::Form("result", message, fields)
    }

    pub fn failure(&mut self, conflict: bool, message: String) -> Effect {
        if self.document.is_none() {
            self.path = None;
        }
        if conflict {
            Effect::Form("conflict", title("conflict-help"), vec![])
        } else {
            self.result(message)
        }
    }

    pub fn history(&self, ids: Vec<String>) -> Effect {
        if ids.is_empty() {
            return self.result(title("no-history"));
        }
        let mut field = choice("backup_id", &title("history"), ids);
        field.required = true;
        Effect::Form("history", String::new(), vec![field])
    }

    fn clear_restore(&mut self) {
        self.restore_id = None;
        self.restore_text = None;
        self.restore_removes = false;
    }

    fn detach_edited_recovery(&mut self, text: &str) {
        if self.restore_id.is_some() && self.restore_text.as_deref() != Some(text) {
            self.clear_restore();
        }
    }

    pub fn preview(&mut self, content: &str) -> Option<Effect> {
        self.detach_edited_recovery(content);
        let document = self.document.as_ref()?;
        let mut text = difference(&document.content, content);
        if self.restore_removes {
            text.push_str(&format!("\n{}", title("restore-absence")));
        }
        for (key, label, original) in properties(document) {
            if let Some(value) = self.properties.get(key) {
                text.push_str(&format!("\n{}: {original} → {value}", title(label)));
            }
        }
        Some(Effect::Form("preview", text, vec![]))
    }

    pub fn save_disabled(&self, fields: &[Field]) -> bool {
        match self.check {
            ConfigCheck::Failed(_) => true,
            ConfigCheck::Passed => false,
            _ => !fields
                .iter()
                .any(|f| f.id == "allow_unvalidated" && f.value == "true"),
        }
    }

    pub fn submit(
        &mut self,
        action: &str,
        fields: Vec<Field>,
        text: impl FnOnce() -> String,
    ) -> Option<Effect> {
        use Effect::*;
        if action == "check" {
            if self.checked_content.as_deref() != Some(text().as_str()) {
                return Some(Preview);
            }
            if self.save_disabled(&fields) {
                return None;
            }
        }
        let mut values: Values = fields.into_iter().map(|f| (f.id, f.value)).collect();
        Some(match action {
            "result" | "menu" => {
                let (key, actions) = if action == "result" {
                    ("next", &[Action::History, Action::Logs, Action::Reload][..])
                } else {
                    ("action", MENU)
                };
                let selected = values.get(key)?;
                let action = actions
                    .iter()
                    .find(|a| &msg!(a.label()).render_current() == selected)?;
                return self.activate(*action);
            }
            "open" => Open(values.remove("path")?.into()),
            "reload" => Request("reload", values),
            "properties" => {
                self.properties = values;
                Preview
            }
            "preview" => Request("check", Values::new()),
            "check" => Request(
                if self.restore_id.is_some() {
                    "restore"
                } else {
                    "apply"
                },
                values,
            ),
            "history" => {
                self.restore_id = Some(values.remove("backup_id")?);
                Request("preview_restore", Values::new())
            }
            "conflict" => Request("rebase", Values::new()),
            _ => return None,
        })
    }

    pub fn request_values(
        &mut self,
        action: &str,
        extra: Values,
        text: impl FnOnce() -> String,
    ) -> Values {
        let mut values = self.properties.clone();
        if let Some(document) = &self.document {
            values.insert("expected_version".into(), document.version.clone());
            if action == "reload"
                && document.validator == "sshd"
                && let Some(id) = &document.backup_id
            {
                values.insert("backup_id".into(), id.clone());
            }
        }
        if action == "compare"
            && let Some(path) = &self.compare_path
        {
            values.insert("path".into(), path.clone());
        }
        if let Some(unit) = &self.service {
            values.insert("service".into(), unit.clone());
        }
        values.insert("scope".into(), self.scope.clone());
        if matches!(action, "check" | "apply" | "permissions" | "restore") {
            let text = text();
            if action != "permissions" {
                self.detach_edited_recovery(&text);
            }
            if action != "restore" {
                values.insert("content".into(), text);
            }
        }
        if let Some(id) = &self.restore_id
            && action != "reload"
        {
            values.insert("backup_id".into(), id.clone());
        }
        values.extend(extra);
        values
    }

    fn infer_service(&mut self, document: &ConfigDocument, sshd_installed: impl FnOnce() -> bool) {
        if self.service.is_some() {
            return;
        }
        match document.validator.as_str() {
            "sshd" => {
                self.service = Some(
                    if sshd_installed() {
                        "sshd.service"
                    } else {
                        "ssh.service"
                    }
                    .into(),
                )
            }
            "systemd" => {
                self.service = document
                    .path
                    .components()
                    .filter_map(|c| c.as_os_str().to_str())
                    .find_map(|name| {
                        name.strip_suffix(".service.d")
                            .map(|n| format!("{n}.service"))
                    })
                    .or_else(|| {
                        document
                            .path
                            .file_name()?
                            .to_str()
                            .filter(|name| name.ends_with(".service"))
                            .map(String::from)
                    });
                if document.path.to_string_lossy().contains("/systemd/user/") {
                    self.scope = "user".into();
                }
            }
            _ => {}
        }
    }

    fn checked(&mut self, document: ConfigDocument, current: &str) -> Effect {
        self.checked_content = Some(document.content);
        self.check = document.check;
        let (message, fields) = match &self.check {
            ConfigCheck::Passed => (title("check-passed"), vec![]),
            ConfigCheck::Failed(reason) => (format!("{}\n{reason}", title("check-failed")), vec![]),
            other => {
                let reason = if let ConfigCheck::Unavailable(reason) = other {
                    reason.as_str()
                } else {
                    ""
                };
                (
                    format!("{}\n{reason}", title("unchecked")),
                    vec![toggle("allow_unvalidated", "allow-unvalidated")],
                )
            }
        };
        let preview = self
            .document
            .as_ref()
            .map(|d| difference(&d.content, current))
            .unwrap_or_default();
        Effect::Form("check", format!("{message}\n\n{preview}"), fields)
    }

    fn saved(&mut self, document: ConfigDocument) -> Vec<Effect> {
        let old = self.document.as_ref();
        let content_changed = old
            .is_none_or(|old| old.content != document.content || old.existed != document.existed);
        let properties_changed = old.is_none_or(|old| {
            (old.uid, old.gid, old.mode) != (document.uid, document.gid, document.mode)
        });
        let state = |changed| title(if changed { "applied" } else { "unchanged" });
        let report = format!(
            "{}: {}\n{}: {}\n{}",
            title("content"),
            state(content_changed),
            title("properties"),
            state(properties_changed),
            title("saved")
        );
        let text = document.content.clone();
        self.document = Some(document);
        self.clear_restore();
        self.properties.retain(|k, _| k == "validator");
        vec![
            Effect::Replace(text),
            Effect::Status(msg!("app-editor-config-saved").into()),
            self.result(report),
        ]
    }

    pub fn finish(
        &mut self,
        action: &str,
        document: ConfigDocument,
        text: impl FnOnce() -> String,
        sshd_installed: impl FnOnce() -> bool,
    ) -> Vec<Effect> {
        use Effect::*;
        match action {
            "read" | "rebase" => {
                let mut content = if action == "rebase" {
                    text()
                } else {
                    document.content.clone()
                };
                if let Some(draft) = self.draft.take() {
                    if draft
                        .expected_content
                        .as_ref()
                        .is_some_and(|s| s != &document.content)
                    {
                        let original = document.content.clone();
                        self.document = Some(document);
                        return vec![Replace(original), self.result(title("draft-stale"))];
                    }
                    content = draft.content;
                    self.properties.insert("validator".into(), draft.validator);
                    self.service = draft.service;
                    self.scope = draft.scope;
                }
                self.infer_service(&document, sshd_installed);
                self.document = Some(document);
                let mut effects = vec![
                    Replace(content),
                    Status(msg!("app-editor-config-loaded").into()),
                ];
                if action == "read" && self.compare_path.is_some() {
                    effects.push(Request("compare", Values::new()));
                } else if action == "rebase" {
                    effects.push(Preview);
                }
                effects
            }
            "compare" | "preview_restore" if self.document.is_some() => {
                if action == "preview_restore" {
                    self.restore_text = Some(document.content.clone());
                    self.restore_removes = !document.existed;
                    self.properties.extend(
                        properties(&document).map(|(key, _, value)| (key.to_owned(), value)),
                    );
                }
                vec![Replace(document.content), Preview]
            }
            "check" => vec![self.checked(document, &text())],
            "apply" | "permissions" | "restore" => self.saved(document),
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(text: &str) -> ConfigDocument {
        ConfigDocument {
            path: "/etc/test.conf".into(),
            content: text.into(),
            version: "v1".into(),
            existed: true,
            uid: 0,
            gid: 0,
            mode: 0o640,
            validator: "none".into(),
            check: ConfigCheck::NotChecked,
            backup_id: None,
        }
    }

    #[test]
    fn only_the_current_configuration_target_opens_review() {
        let target = Path::new("original.conf");
        let state = State::default();
        assert!(state.check_document_change().is_ok());
        assert_eq!(state.save_action(target), None);

        let state = State::open(target.to_owned());
        assert!(state.check_document_change().is_err());
        assert_eq!(state.save_action(target), Some(Action::Preview));
        assert_eq!(state.save_action(Path::new("copy.bin")), None);
    }

    #[test]
    fn diff_keeps_newline_changes_and_bounds_output() {
        crate::RESOURCES
            .with_language("en-US", || {
                assert!(difference("a\n", "a").contains("No newline"));
                assert!(difference("same\nold\nend\n", "same\nnew\nend\n").contains("-old\n+new"));
                for after in ["a\n".repeat(200_000), "b".repeat(200_000)] {
                    assert!(difference("", &after).len() < 70_000);
                }
            })
            .unwrap();
    }

    #[test]
    fn menu_and_property_previews_use_file_permissions_in_both_languages() {
        for lang in ["en-US", "zh-CN"] {
            crate::RESOURCES
                .with_language(lang, || {
                    let expected = if lang == "en-US" {
                        ("System configuration files…", "Check configuration")
                    } else {
                        ("系统配置文件…", "配置检查")
                    };
                    assert_eq!(title("menu"), expected.0);
                    assert_eq!(submit_label("preview"), expected.1);
                    let mut state = State {
                        path: Some("/etc/test.conf".into()),
                        document: Some(document("test")),
                        ..State::default()
                    };
                    let Some(Effect::Form("menu", _, mut menu)) = state.activate(Action::Menu)
                    else {
                        panic!()
                    };
                    menu[0].value = title("properties");
                    let Some(Effect::Form("properties", _, mut fields)) =
                        state.submit("menu", menu, || unreachable!())
                    else {
                        panic!()
                    };
                    assert_eq!(fields[2].value, "0640");
                    fields[2].value = "0600".into();
                    assert!(matches!(
                        state.submit("properties", fields, || unreachable!()),
                        Some(Effect::Preview)
                    ));
                    let Some(Effect::Form("preview", text, _)) = state.preview("test") else {
                        panic!()
                    };
                    assert!(text.contains(&title("permissions")));
                    assert!(text.contains("0640 → 0600"));
                    assert!(!text.contains("app-editor-"));
                })
                .unwrap();
        }
    }

    #[test]
    fn checks_apply_to_the_reviewed_text_and_unchecked_saves_require_consent() {
        let mut state = State {
            document: Some(document("old")),
            ..Default::default()
        };
        let mut result = document("new");
        result.check = ConfigCheck::Unavailable("no validator".into());
        let Effect::Form("check", _, mut fields) = state.checked(result, "new") else {
            panic!()
        };
        assert!(state.save_disabled(&fields));
        assert!(
            state
                .submit("check", fields.clone(), || "new".into())
                .is_none()
        );
        fields[0].value = "true".into();
        assert!(!state.save_disabled(&fields));
        assert!(matches!(
            state.submit("check", fields.clone(), || "changed".into()),
            Some(Effect::Preview)
        ));
        assert!(matches!(
            state.submit("check", fields.clone(), || "new".into()),
            Some(Effect::Request("apply", _))
        ));
        state.check = ConfigCheck::Failed("error".into());
        assert!(state.submit("check", fields, || "new".into()).is_none());
    }

    #[test]
    fn a_changed_source_rejects_the_prepared_draft_and_does_not_open_a_compare_file() {
        let mut state = State {
            draft: Some(ConfigDraft {
                expected_content: Some("old".into()),
                content: "candidate".into(),
                path: "/etc/test.conf".into(),
                validator: "systemd".into(),
                service: None,
                scope: "system".into(),
            }),
            compare_path: Some("next".into()),
            ..Default::default()
        };
        let effects = state.finish(
            "read",
            document("changed"),
            || unreachable!(),
            || unreachable!(),
        );
        assert!(
            matches!(effects.as_slice(), [Effect::Replace(text), Effect::Form("result", _, _)] if text=="changed")
        );
        assert!(state.properties.is_empty());
    }

    #[test]
    fn only_a_successful_open_can_attach_comparison_and_service_data() {
        let path = std::env::temp_dir().join("unit.service");
        let state = State::from_fields(Values::from([
            ("path".into(), path.to_string_lossy().into_owned()),
            ("content".into(), "changed".into()),
            ("expected_content".into(), "original".into()),
            ("compare_path".into(), "other".into()),
            ("scope".into(), "user".into()),
            ("service".into(), "unit.service".into()),
        ]))
        .unwrap();
        assert!(state.check_open(true).is_err());
        assert!(state.check_open(false).is_ok());
        assert_eq!(state.compare_path.as_deref(), Some("other"));
        let draft = state.draft.unwrap();
        assert_eq!(draft.path, path);
        assert_eq!(draft.validator, "auto");
        assert_eq!(draft.service.as_deref(), Some("unit.service"));
        assert_eq!(draft.scope, "user");
        assert_eq!(draft.expected_content.as_deref(), Some("original"));
        assert!(State::open("relative".into()).check_open(false).is_err());
        assert!(State::from_fields(Values::new()).is_none());
    }

    #[test]
    fn service_context_uses_the_unit_and_the_last_saved_ssh_backup() {
        let mut state = State::default();
        let mut unit = document("sample");
        unit.path = "/home/user/.config/systemd/user/demo.service.d/override.conf".into();
        unit.validator = "systemd".into();
        state.finish("read", unit, || unreachable!(), || unreachable!());
        assert_eq!(state.service.as_deref(), Some("demo.service"));
        assert_eq!(state.scope, "user");
        assert!(matches!(
            state.activate(Action::Reload),
            Some(Effect::Form("reload", _, _))
        ));
        let mut state = State::default();
        let mut ssh = document("sample");
        ssh.validator = "sshd".into();
        ssh.backup_id = Some("saved".into());
        state.finish("read", ssh, || unreachable!(), || false);
        assert_eq!(state.service.as_deref(), Some("ssh.service"));
        state.restore_id = Some("other".into());
        let values = state.request_values("reload", Values::new(), || unreachable!());
        assert_eq!(values["backup_id"], "saved");
        assert_eq!(values["expected_version"], "v1");
        assert!(!values.contains_key("content"));
    }
}
