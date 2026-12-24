use super::*;
use crate::process_host::registry::Entry;
use tundra_sdk::{App, Close};

type Route = (RoutedTarget, ShellCommand);

pub(in crate::session) struct Display<'a> {
    pub terminal: Option<&'a CommandLineHost>,
    pub now: Instant,
    pub aspect: ui::TerminalCellAspectRatio,
}

pub(in crate::session) struct Binding {
    application: fn(&ShellSession) -> Option<Entry>,
    pub focus: ShellComponent,
    reflow: fn(&mut ShellSession, Instant),
    pub view: fn(&ShellSession, Display<'_>) -> Box<dyn ui::ScreenContent>,
    pub key: fn(&ShellSession, &KeyInput) -> Route,
    pub pointer:
        fn(&mut ShellSession, MouseInput, Option<ShellComponent>, Instant) -> Option<Route>,
    close: fn(&mut ShellSession, PageInstanceId) -> Option<Close>,
}

fn component(target: ShellComponent, command: ShellCommand) -> Route {
    (RoutedTarget::Component(target), command)
}

impl ShellSession {
    pub(in crate::session) fn page_application(&self) -> Option<Entry> {
        (self.content_screen().binding().application)(self)
    }

    pub(in crate::session) fn page_command(
        &self,
        key: tundra_sdk::help::Key,
    ) -> Option<&'static str> {
        self.page_application()?.command(key)
    }

    // Shell and ordinary hosts use layer pages as return points without owning their controls.
    fn owns_controls(&self, screen: ShellScreen) -> bool {
        match screen {
            ShellScreen::Home => self.owns_home(),
            ShellScreen::FirstRunSetup => self.window_owner != window_launch::WindowOwner::Shell,
            _ => true,
        }
    }

    pub(in crate::session) fn reflow_page(&mut self, now: Instant) {
        let screen = self.content_screen();
        if self.owns_controls(screen) {
            (screen.binding().reflow)(self, now);
        }
    }

    // A close probe must not create an App or revive a page that has already gone away.
    pub(in crate::session) fn page_app_close(&mut self, id: PageInstanceId) -> Option<Close> {
        let screen = self.pages.screens.get(&id)?;
        (screen.binding().close)(self, id)
    }

    fn probe_file_close(&mut self, id: PageInstanceId) -> Option<Close> {
        self.with_page_context(id, |state| {
            let listing = state.file_listing(state.app.explorer_state()?);
            // A cancelled close must preserve the current picker and its draft.
            let mut app = state.pages.explorer.application.get()?.clone();
            app.update(tundra_sdk::files::Event::Listing(listing));
            Some(app.request_close())
        })?
    }
}

// A binding owns its controls and may use a document or directory model.
// Background delivery selects the same bindings as the foreground page.
macro_rules! template_bindings {
    ($($field:ident: $state:ty => $screen:ident $(| $owner:ident)* $(, $model:ident)? { $($driver:tt)* })+) => {
        #[derive(Debug, Clone, Default, PartialEq, Eq)]
        pub(in crate::session) struct TemplateBindings {
            pub(in crate::session) screens: BTreeMap<PageInstanceId, ShellScreen>,
            pub(in crate::session) common: PageInstances<CommonPageState>,
            $(pub(in crate::session) $field: PageInstances<$state>,)+
        }

        #[derive(Clone, Copy)]
        pub(in crate::session) struct Selection {
            common: Option<PageInstanceId>,
            $($field: Option<PageInstanceId>,)+
        }

        impl ShellScreen {
            pub(in crate::session) fn binding(self) -> &'static Binding {
                match self {
                    $(Self::$screen => &Binding { $($driver)* },)+
                    Self::ExitConfirm => &Binding {
                        application: |_| Some(Entry::Home),
                        focus: ShellComponent::ExitDialog,
                        reflow: |_, _| {},
                        view: |state, _| Box::new(state.to_home_view_model()),
                        key: ShellSession::route_exit_confirm_key,
                        pointer: |_, _, _, _| None,
                        close: |_, _| None,
                    }
                }
            }
        }

        impl TemplateBindings {
            pub(in crate::session) fn remove(&mut self, id: PageInstanceId) {
                self.screens.remove(&id);
                self.common.remove(id);
                $(self.$field.remove(id);)+
            }

            pub(in crate::session) fn selection(&self) -> Selection {
                Selection {
                    common: self.common.selected_id(),
                    $($field: self.$field.selected_id(),)+
                }
            }

            pub(in crate::session) fn nearest(&self, path: impl DoubleEndedIterator<Item=PageInstanceId> + Clone) -> Selection {
                Selection {
                    common: path.clone().next_back(),
                    $($field: path.clone().rev().find(|&id| self.$field.get(id).is_some()),)+
                }
            }
        }

        impl ShellSession {
            pub(in crate::session) fn bind_page(&mut self, id: PageInstanceId, screen: ShellScreen) {
                let pages = &mut self.ui.pages;
                pages.screens.insert(id, screen);
                pages.common.create(id);
                pages.common.select(Some(id));
                pages.common.focused_component = screen.binding().focus;
                self.app.select_notification_page(id);
                if !self.owns_controls(screen) {
                    return;
                }
                $(
                    if matches!(screen, ShellScreen::$screen $(| ShellScreen::$owner)*) {
                        self.ui.pages.$field.create(id);
                        self.ui.pages.$field.select(Some(id));
                        $(self.app.register_page(id, crate::host_state::ServiceKind::$model);)?
                    }
                )+
                if matches!(self.pages.common.focused_component, ShellComponent::Wizard(_)) {
                    self.configure_setup();
                    self.begin_setup_step();
                }
            }

            pub(in crate::session) fn select_owner(&mut self, id: PageInstanceId) {
                let pages = &mut self.ui.pages;
                pages.common.select(Some(id));
                $(
                    if pages.$field.get(id).is_some() {
                        pages.$field.select(Some(id));
                        $(self.app.select_page(Some(id), crate::host_state::ServiceKind::$model);)?
                    }
                )+
            }

            pub(in crate::session) fn restore_bindings(&mut self, selected: Selection) {
                let pages = &mut self.ui.pages;
                pages.common.select(selected.common.filter(|id| pages.common.get(*id).is_some()));
                $(
                    pages.$field.select(selected.$field.filter(|id| pages.$field.get(*id).is_some()));
                    $(self.app.select_page(pages.$field.selected_id(), crate::host_state::ServiceKind::$model);)?
                )+
            }
        }
    };
}

// Extra owners after | use the controls for embedded content, without starting another App.
template_bindings! {
    home: HomePageState => Home {
        application: |_| Some(Entry::Home),
        focus: ShellComponent::Home,
        reflow: |state, _| state.sync_home_viewport(),
        view: |state, _| Box::new(state.to_home_view_model()),
        key: ShellSession::route_home_key,
        pointer: |_, _, _, _| None,
        close: |state, id| Some(state.pages.home.get_mut(id)?.app.as_mut()?.request_close()),
    }
    setup: SetupPageState => FirstRunSetup {
        application: |state| Some(state.window_owner.template_entry(Entry::Setup)),
        focus: ShellComponent::Wizard("Wizard"),
        reflow: |state, _| state.ensure_touch_auth_focus_visible(),
        view: |state, _| Box::new(state.to_setup_view_model()),
        key: ShellSession::route_setup_key,
        pointer: |state, mouse, hit, _| Some(state.route_setup_mouse(mouse, hit)),
        close: |state, id| Some(state.pages.setup.get_mut(id)?.app.get_mut()?.request_close()),
    }
    launcher: LauncherPageState => Launcher, Launcher {
        application: |_| Some(Entry::Launcher),
        focus: ShellComponent::Launcher,
        reflow: |state, _| state.sync_launcher_viewport(),
        view: |state, _| Box::new(state.to_launcher_view_model()),
        key: ShellSession::route_launcher_key,
        pointer: |state, mouse, _, now| Some(state.route_launcher_mouse(mouse, now)),
        close: |state, id| Some(state.pages.launcher.get_mut(id)?.app.as_mut()?.request_close()),
    }
    browser: BrowserPageState => Browser {
        application: |state| Some(state.window_owner.template_entry(Entry::Browser)),
        focus: ShellComponent::Browser,
        reflow: |_, _| {},
        view: |state, _| Box::new(state.pages.browser.view.clone()),
        key: |_, key| component(ShellComponent::Browser, ShellCommand::BrowserInput(InputEvent::Key(key.clone()))),
        pointer: |_, mouse, _, _| Some(component(ShellComponent::Browser, ShellCommand::BrowserInput(InputEvent::Mouse(mouse)))),
        close: |state, id| Some(state.pages.browser.get_mut(id)?.app.as_mut()?.request_close()),
    }
    clock: ClockPageState => Clock {
        application: |state| Some(state.window_owner.template_entry(Entry::Clock)),
        focus: ShellComponent::ClockNewButton,
        reflow: ShellSession::sync_clock_window_at,
        view: |state, display| Box::new(state
            .to_clock_view_model_at(&state.app.snapshot().clock, display.now)
            .with_terminal_cell_aspect_ratio(display.aspect)),
        key: ShellSession::route_clock_key,
        pointer: |state, mouse, hit, _| Some(state.route_clock_mouse(mouse, hit)),
        close: |state, id| Some(state.pages.clock.get_mut(id)?.clock_app.as_mut()?.request_close()),
    }
    settings: SettingsPageState => Settings {
        application: |state| Some(state.window_owner.template_entry(Entry::Settings)),
        focus: ShellComponent::Settings,
        reflow: |state, _| state.clamp_settings_scroll(),
        view: |state, _| Box::new(state.to_settings_view_model().expect("Settings requires an authenticated session")),
        key: |_, key| component(ShellComponent::Settings, ShellCommand::SettingsKey(key.clone())),
        pointer: |_, mouse, _, _| Some(component(ShellComponent::Settings, ShellCommand::SettingsPointer(mouse))),
        close: |state, id| Some(state.pages.settings.get_mut(id)?.app.get_mut()?.request_close()),
    }
    system_status: SystemStatusPageState => SystemStatus {
        application: |state| Some(state.window_owner.template_entry(Entry::SystemStatus)),
        focus: ShellComponent::SystemStatus,
        reflow: |state, _| state.clamp_system_status_dashboard_scroll(),
        view: |state, _| Box::new(state.to_system_status_view_model().expect("System Status requires an authenticated session")),
        key: ShellSession::route_system_status_key,
        pointer: |state, mouse, hit, now| Some(state.route_system_status_mouse(mouse, hit, now)),
        close: |state, id| Some(state.pages.system_status.get_mut(id)?.dashboard_app.get_mut()?.request_close()),
    }
    command_line: CommandLinePageState => CommandLine {
        application: |_| Some(Entry::CommandLine),
        focus: ShellComponent::CommandLine,
        reflow: |_, _| {},
        view: |_, display| Box::new(display.terminal.expect("terminal service for a terminal page").view_model()),
        key: |_, key| component(ShellComponent::CommandLine, ShellCommand::CommandLineKey(key.clone())),
        pointer: |_, _, _, _| Some(component(ShellComponent::CommandLine, ShellCommand::CaptureOverlayInput)),
        // The terminal service asks each live PTY for its close decision.
        close: |_, _| None,
    }
    explorer: ExplorerPageState => Explorer, Explorer {
        application: |state| Some(state.window_owner.template_entry(Entry::Explorer)),
        focus: ShellComponent::Explorer,
        reflow: |state, _| state.reflow_explorer_focus(),
        view: |state, _| Box::new(state.to_explorer_layout_view_model()),
        key: ShellSession::route_explorer_key,
        pointer: |state, mouse, hit, now| Some(state.route_explorer_mouse(mouse, hit, now)),
        close: ShellSession::probe_file_close,
    }
    editor: EditorPageState => Editor, Editor {
        application: |state| Some(if state.pages.editor.script_enabled() { Entry::ScriptEditor } else { state.window_owner.template_entry(Entry::Editor) }),
        focus: ShellComponent::Editor,
        reflow: |state, _| {
            if state.pages.editor.editor_soft_wrap {
                state.reveal_source_caret();
            }
            if state.config_editor_active() {
                state.resize_management_terminal();
            }
        },
        view: |state, _| if state.pages.editor.script_enabled() {
            Box::new(state.to_script_view_model())
        } else {
            Box::new(state.to_editor_view_model())
        },
        key: |_, key| component(ShellComponent::Editor, ShellCommand::EditorKey(key.clone())),
        pointer: |_, mouse, _, _| Some(component(ShellComponent::Editor, ShellCommand::EditorPointer(mouse))),
        // The document service checks dirty revisions and waits for saves before this probe.
        close: |_, _| None,
    }
    diagnostics: DiagnosticsPageState => Diagnostics | SystemStatus, Diagnostics {
        application: |_| None,
        focus: ShellComponent::Diagnostics,
        reflow: |_, _| {},
        view: |state, _| Box::new(state.to_diagnostics_view_model()),
        key: ShellSession::route_diagnostics_key,
        pointer: |state, mouse, hit, _| Some(state.route_diagnostics_mouse(mouse, hit)),
        close: |_, _| None,
    }
    logs: LogsPageState => Logs | Editor {
        application: |state| Some(state.window_owner.template_entry(Entry::Logs)),
        focus: ShellComponent::Logs,
        reflow: |_, _| {},
        view: |state, _| Box::new(state.to_logs_display_model()),
        key: |_, key| component(ShellComponent::Logs, ShellCommand::LogsKey(key.clone())),
        pointer: |state, mouse, hit, _| {
            (hit == Some(ShellComponent::Logs) || state.logs_pointer_drag_active())
                .then(|| component(ShellComponent::Logs, ShellCommand::LogsPointer(mouse)))
        },
        close: |state, id| Some(state.pages.logs.get_mut(id)?.logs_app.get_mut()?.request_close()),
    }
    management: ManagementPageState => Management | Editor {
        application: |state| state.management_help_kind().map(Entry::Management),
        focus: ShellComponent::Management,
        reflow: |state, _| state.resize_management_terminal(),
        view: |state, _| Box::new(state.to_management_view_model()),
        key: |_, key| component(ShellComponent::Management, ShellCommand::ManagementKey(key.clone())),
        pointer: |state, mouse, hit, _| {
            (hit == Some(ShellComponent::Management) || state.management_pointer_drag_active())
                .then(|| component(ShellComponent::Management, ShellCommand::ManagementPointer(mouse)))
        },
        close: |state, id| Some(state.pages.management.get_mut(id)?.management_state.request_close()),
    }
}
