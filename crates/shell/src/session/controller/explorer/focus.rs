use crate::session::*;
use ui::{ExplorerFocus, ExplorerSaveFocus};

impl ShellSession {
    pub(in crate::session) fn set_explorer_focus(&mut self, focus: ExplorerFocus) {
        if matches!(
            (self.pages.explorer.explorer_input_mode, focus),
            (ExplorerInputMode::Address, ExplorerFocus::Address)
                | (ExplorerInputMode::Search, ExplorerFocus::Search)
        ) {
            return;
        }
        if matches!(
            self.pages.explorer.explorer_input_mode,
            ExplorerInputMode::Address | ExplorerInputMode::Search
        ) {
            self.finish_explorer_input();
        }
        self.pages.explorer.interaction.focus = focus;
        if let ExplorerPurpose::EditorSaveAs { input, .. } =
            &mut self.pages.explorer.explorer_purpose
        {
            input.set_focused(focus == ExplorerFocus::SavePicker(ExplorerSaveFocus::Filename));
        }
    }

    pub(in crate::session) fn reflow_explorer_focus(&mut self) {
        if self.pages.explorer.explorer_input_mode != ExplorerInputMode::Browse {
            return;
        }
        let model = self.to_explorer_layout_view_model();
        let layout = ui::explorer_layout(self.touch_main(), &model);
        if let Some(focus) = layout.focus_after_reflow(&model) {
            self.set_explorer_focus(focus);
            self.pages.explorer.interaction.layout_focus(focus, &layout);
        }
    }

    pub(in crate::session) fn move_explorer_focus(&mut self, reverse: bool) {
        let mut model = self.to_explorer_layout_view_model();
        model.address_editing = false;
        let layout = ui::explorer_layout(self.touch_main(), &model);
        let Some(focus) = layout.next_focus(&model, reverse) else {
            return;
        };
        self.set_explorer_focus(focus);
        self.pages.explorer.interaction.layout_focus(focus, &layout);
        if focus == ExplorerFocus::Search {
            self.prepare_explorer_input(ExplorerInputMode::Search);
        }
    }

    pub(in crate::session) fn activate_explorer_focus(&mut self, platform: &dyn Platform) {
        let model = self.to_explorer_layout_view_model();
        let layout = ui::explorer_layout(self.touch_main(), &model);
        let Some((focus, area)) = layout
            .focus_targets(&model)
            .into_iter()
            .find(|(focus, _)| *focus == model.focus)
        else {
            return;
        };
        match focus {
            ExplorerFocus::Toolbar(action) => {
                self.activate_explorer_toolbar(action, (area.x, area.y), platform);
            }
            ExplorerFocus::Breadcrumb(index) => self.activate_explorer_breadcrumb(index, platform),
            ExplorerFocus::Address => self.begin_explorer_input(ExplorerInputMode::Address),
            ExplorerFocus::Search => self.begin_explorer_input(ExplorerInputMode::Search),
            ExplorerFocus::Sidebar => {
                if let Some(index) = model.quick_location_focus {
                    self.activate_explorer_quick_location(index, platform);
                }
            }
            ExplorerFocus::CancelOperation => {
                self.apply_explorer_command(ExplorerCommand::CancelOperation, platform);
            }
            ExplorerFocus::Files | ExplorerFocus::SavePicker(_) => {}
        }
    }

    pub(in crate::session) fn move_explorer_location_focus(&mut self, key: InputKey) {
        let model = self.to_explorer_layout_view_model();
        self.pages
            .explorer
            .interaction
            .navigate_location(&KeyInput::new(key), &model);
    }

    pub(super) fn remember_explorer_location(&mut self, index: usize) {
        if let Some(location) = self
            .app
            .explorer_state()
            .and_then(|state| state.quick_locations.get(index))
        {
            self.ui
                .pages
                .explorer
                .interaction
                .remember_location(location.id.clone());
        }
    }
}
