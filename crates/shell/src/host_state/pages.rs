use session_core::{PageInstanceId, PageInstances};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceKind {
    Explorer,
    Launcher,
    Editor,
    Diagnostics,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct EditorPageModel {
    pub state: Option<document_engine::EditorState>,
    pub effects: std::collections::VecDeque<document_engine::EditorEffect>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct PageServices {
    pub explorer: PageInstances<Option<file_service::ExplorerState>>,
    pub launcher: PageInstances<Option<launch_service::LauncherState>>,
    pub editor: PageInstances<EditorPageModel>,
    pub diagnostics: PageInstances<Option<diagnostic_service::DiagnosticsSnapshot>>,
}

impl PageServices {
    pub fn register(&mut self, id: PageInstanceId, kind: ServiceKind) {
        match kind {
            ServiceKind::Explorer => self.explorer.create(id),
            ServiceKind::Launcher => self.launcher.create(id),
            ServiceKind::Editor => self.editor.create(id),
            ServiceKind::Diagnostics => self.diagnostics.create(id),
        }
        self.select(Some(id), kind);
    }
    pub fn select(&mut self, id: Option<PageInstanceId>, kind: ServiceKind) {
        match kind {
            ServiceKind::Explorer => self.explorer.select(id),
            ServiceKind::Launcher => self.launcher.select(id),
            ServiceKind::Editor => self.editor.select(id),
            ServiceKind::Diagnostics => self.diagnostics.select(id),
        }
    }
    pub fn remove(&mut self, id: PageInstanceId) {
        self.explorer.remove(id);
        self.launcher.remove(id);
        self.editor.remove(id);
        self.diagnostics.remove(id);
    }
}
