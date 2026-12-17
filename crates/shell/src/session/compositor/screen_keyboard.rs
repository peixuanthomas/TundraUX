//! The debug keyboard uses the same final frame owner as normal Shell pages.
use super::{ScreenCompositor, ShellSession};
use ratatui::{Frame, layout::Rect, widgets::Paragraph};
use ui::{RenderContext, ScreenKeyboardLayout, ScreenKeyboardViewModel};

impl ScreenCompositor {
    pub(super) fn render_input_keyboard(
        &self,
        frame: &mut Frame<'_>,
        state: &ShellSession,
        context: &RenderContext,
    ) {
        let Some(launcher) = state.keyboard_launcher_area() else {
            return;
        };
        let layout = state.input_keyboard_layout();
        let launcher_focused = state
            .auto_admin_view()
            .is_some_and(|model| model.button_focus == Some(0));
        let mut keyboard_context = context.clone();
        if let Some(buttons) = &mut keyboard_context.buttons {
            buttons.keyboard_focus_visible &= launcher_focused;
        }
        if state.input_keyboard_open() || state.screen_keyboard.visibility > 0 {
            state
                .screen_keyboard
                .render_panel(frame, &layout, &keyboard_context);
        }
        if layout
            .buttons
            .iter()
            .any(|button| button.action == ui::ScreenKeyboardAction::ToggleKeyboard)
        {
            return;
        }
        render_keyboard_launcher(
            frame,
            launcher,
            state.input_keyboard_open(),
            launcher_focused,
            context,
        );
    }

    pub(crate) fn keyboard_demo_layout(
        bounds: Rect,
        collapsed: bool,
        visibility: u16,
        aa_test: bool,
        context: &RenderContext,
        section: ui::ScreenKeyboardSection,
    ) -> ScreenKeyboardLayout {
        if aa_test {
            ui::screen_keyboard_aa_layout(bounds, collapsed, visibility, context, section)
        } else {
            ui::screen_keyboard_layout_with_visibility(bounds, collapsed, visibility, section)
        }
    }

    pub(crate) fn render_keyboard_demo(
        frame: &mut Frame<'_>,
        layout: &ScreenKeyboardLayout,
        model: &ScreenKeyboardViewModel<'_>,
        aa_test: bool,
        context: &RenderContext,
    ) {
        let bounds = frame.area();
        if !aa_test {
            ui::render_screen_keyboard(frame, bounds, layout, model, context);
            return;
        }
        let chrome = ui::ShellChromeViewModel {
            build_mode: i18n::tr!("screen-keyboard-test-aa"),
            display_mode: ui::HomeDisplayMode::Debug,
            terminal_size: (bounds.width, bounds.height),
            back_button_hovered: false,
            help_available: false,
            title_focused: false,
            help_button_hovered: false,
            help_button_focused: false,
            status: ui::StatusViewModel {
                status: i18n::tr!("screen-keyboard-aa-safe"),
                toast: None,
                error: None,
                alert_tone: ui::NotificationTone::Info,
                time_button_label: Some(chrono::Local::now().format("%H:%M:%S").to_string()),
                time_button_selected: false,
            },
        };
        let shell =
            ui::ShellFrameLayout::new(bounds, chrome.status.time_button_label.as_deref(), context)
                .with_help_button(chrome.help_available);
        ui::components::Surface::new().render_frame(frame, bounds, context);
        frame.render_widget(
            Paragraph::new(i18n::tr!("aa-preview-page-content"))
                .style(context.compatibility_theme().muted_style()),
            shell.main,
        );
        // Background chrome is deliberately inactive while the AA test is open.
        let mut background = context.clone();
        background.buttons = None;
        ui::render_shell_chrome(frame, &shell, &chrome, &background);
        ui::render_screen_keyboard_aa_test(frame, layout, model, context);
        // Paint last so the keyboard owns the bottom rows.
        ui::render_screen_keyboard_panel(frame, layout, model, context);
    }
}

pub(super) fn render_keyboard_launcher(
    frame: &mut Frame<'_>,
    area: Rect,
    open: bool,
    focused: bool,
    context: &RenderContext,
) {
    let mut button = ui::components::Button::new(
        "input.keyboard",
        if open {
            i18n::tr!("screen-keyboard-hide")
        } else {
            i18n::tr!("screen-keyboard-show")
        },
    );
    button.set_focused(focused);
    frame.render_widget(ratatui::widgets::Clear, area);
    button.render_borderless_frame(frame, area, &context.compatibility_theme());
}

impl crate::session::screen_keyboard::InputKeyboard {
    pub(in crate::session) fn render_panel(
        &self,
        frame: &mut Frame<'_>,
        layout: &ScreenKeyboardLayout,
        context: &RenderContext,
    ) {
        ui::render_screen_keyboard_panel(
            frame,
            layout,
            &ScreenKeyboardViewModel {
                text: "",
                focus: ui::ScreenKeyboardAction::ToggleKeyboard,
                modifiers: self.modifiers,
                physical_pressed: &self.physical.pressed_actions(),
                last_key: "",
                message: "",
            },
            context,
        );
        if !layout.usable {
            frame.render_widget(ratatui::widgets::Clear, layout.hint);
            frame.render_widget(
                Paragraph::new(i18n::tr!("screen-keyboard-input-small"))
                    .wrap(ratatui::widgets::Wrap { trim: false })
                    .style(context.compatibility_theme().body_style()),
                layout.hint,
            );
        }
    }
}
