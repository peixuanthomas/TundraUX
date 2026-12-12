use ratatui::{Terminal, backend::TestBackend, buffer::Buffer, layout::Rect};
use ui::automation::{FrameCapture, Snapshot};
use ui::components::{
    Button, ContextMenu, ContextMenuItem, DataTable, List, ListItem, Scrollbar, Surface, TabItem,
    Tabs, TextInput,
};
use ui::{RenderContext, TundraTheme};

fn find<'a>(snapshot: &'a Snapshot, suffix: &str) -> &'a shell_control::Node {
    snapshot
        .nodes
        .iter()
        .find(|node| node.id.ends_with(suffix))
        .unwrap_or_else(|| panic!("missing {suffix}: {:?}", snapshot.nodes))
}

fn assert_secret_absent(snapshot: &Snapshot, secret: &str) {
    assert!(!snapshot.lines.join("\n").contains(secret));
    for node in &snapshot.nodes {
        assert!(!node.name.contains(secret), "name leaked in {}", node.id);
        assert!(!node.text.contains(secret), "text leaked in {}", node.id);
    }
}

fn reported_control(id: &str, rect: Rect) -> ui::TerminalControl {
    ui::TerminalControl {
        id: id.into(),
        role: "button".into(),
        name: id.into(),
        rect,
        enabled: true,
        actionable: true,
        sensitive: false,
        focused: false,
    }
}

fn write_terminal_line(snapshot: &mut ui::CommandLineTerminalSnapshot, row: u16, text: &str) {
    let mut column = 0;
    for character in text.chars() {
        snapshot.set_cell(
            column,
            row,
            ui::CommandLineCell {
                symbol: character.to_string(),
                ..Default::default()
            },
        );
        column += unicode_width::UnicodeWidthChar::width(character).unwrap_or(0) as u16;
    }
}

#[test]
fn offset_capture_keeps_uncovered_text_and_clips_controls_without_duplicates() {
    use ratatui::style::Style;
    let bounds = Rect::new(4, 3, 24, 4);
    let capture = FrameCapture::begin(bounds, "offset");
    capture.set_group("page", "page", bounds, false);
    let mut buffer = Buffer::empty(bounds);
    buffer.set_string(5, 4, "left 中A right", Style::default());
    buffer.set_string(5, 5, "secret", Style::default());
    buffer.set_string(24, 6, "tail", Style::default());
    ui::automation::record(ui::automation::node(
        "cell",
        "cell",
        "value",
        Rect::new(10, 4, 3, 1),
    ));
    let mut password =
        ui::automation::node("password", "textbox", "Password", Rect::new(5, 5, 6, 1));
    password.sensitive = true;
    ui::automation::record(password);
    ui::automation::record(ui::automation::node(
        "clipped",
        "button",
        "Tail",
        Rect::new(24, 6, 8, 1),
    ));
    let snapshot = capture.finish(&buffer);
    assert_eq!(find(&snapshot, "/cell").text, "中A");
    let labels = snapshot
        .nodes
        .iter()
        .filter(|node| node.role == "text")
        .map(|node| (node.parent.as_deref(), node.text.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        labels,
        vec![(Some("page"), "left"), (Some("page"), "right")]
    );
    assert_eq!(find(&snapshot, "/clipped").text, "tail");
    assert_eq!(find(&snapshot, "/clipped").rect.width, 4);
    assert!(!find(&snapshot, "/clipped").actionable);
    assert_secret_absent(&snapshot, "secret");
    let full_text = snapshot.lines.join("\n");
    assert_eq!(find(&snapshot, "screen").text, full_text);
    assert_eq!(find(&snapshot, "page").text, full_text);
}

#[test]
fn shared_controls_keep_ids_state_and_hierarchy_when_labels_change() {
    fn capture(label: &str) -> Snapshot {
        let bounds = Rect::new(0, 0, 80, 24);
        let capture = FrameCapture::begin(bounds, "components");
        capture.set_group("page", "page", bounds, false);
        let context = RenderContext::default();
        let theme = context.compatibility_theme();
        let mut buffer = Buffer::empty(bounds);
        Surface::new()
            .titled(label)
            .bordered(true)
            .render(bounds, &mut buffer, &context);
        let mut button = Button::new("save", label).with_current(true);
        button.set_focused(true);
        button.render(Rect::new(2, 2, 12, 3), &mut buffer, &theme);
        let mut disabled = Button::new("delete", label);
        disabled.set_disabled(true);
        disabled.render(Rect::new(16, 2, 12, 3), &mut buffer, &theme);
        let mut input = TextInput::new("query").with_placeholder(label);
        input.set_value("中文A");
        input.set_focused(true);
        input.render(Rect::new(2, 6, 24, 3), &mut buffer, &theme);
        let mut list = List::new(
            "choices",
            vec![
                ListItem::new("first", label),
                ListItem::new("second", label).disabled(true),
            ],
        );
        list.set_focused(true);
        list.render(Rect::new(30, 2, 20, 6), &mut buffer, &theme);
        let mut table = DataTable::new("rows", [label, "Size"], [["alpha", "2"], ["beta", "3"]]);
        table.state.focused = true;
        table.render(Rect::new(2, 10, 30, 5), &mut buffer, &context);
        Tabs::new(
            "views",
            vec![TabItem::new("files", label), TabItem::new("details", label)],
        )
        .render(Rect::new(35, 10, 35, 3), &mut buffer, &theme);
        Scrollbar::new(100, 10, 20).render(Rect::new(77, 2, 1, 15), &mut buffer, &context);
        capture.finish(&buffer)
    }
    let english = capture("Save");
    let chinese = capture("保存");
    let ids = |snapshot: &Snapshot| {
        snapshot
            .nodes
            .iter()
            .filter(|node| node.role != "text")
            .map(|node| node.id.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&english), ids(&chinese));
    assert!(find(&chinese, "/save").selected);
    assert!(find(&chinese, "/save").focused);
    assert_eq!(find(&chinese, "/save").name, "保存");
    assert!(!find(&chinese, "/delete").enabled);
    assert!(!find(&chinese, "/delete").actionable);
    assert!(find(&chinese, "/delete").actions.is_empty());
    assert!(find(&chinese, "/query").text.contains("中文A"));
    assert!(!find(&chinese, "/query").text.contains("中 文 A"));
    assert!(find(&chinese, "/choices/first").focused);
    assert!(!find(&chinese, "/choices/second").actionable);
    assert_eq!(find(&chinese, "/rows/row.0/cell.0").text, "alpha");
    assert_eq!(
        find(&chinese, "/rows/row.0/cell.0").parent.as_deref(),
        Some("page/rows/row.0")
    );
    assert!(find(&chinese, "/views/files").selected);
    assert!(
        find(&chinese, "/scrollbar.vertical/thumb")
            .actions
            .iter()
            .any(|action| action == "drag")
    );
    for node in &chinese.nodes {
        if let Some(parent) = &node.parent {
            assert!(
                chinese
                    .nodes
                    .iter()
                    .any(|candidate| &candidate.id == parent),
                "missing {parent}"
            );
        }
    }
}

#[test]
fn blocked_background_stays_readable_but_only_menu_items_can_act() {
    let bounds = Rect::new(0, 0, 60, 20);
    let capture = FrameCapture::begin(bounds, "home");
    let mut buffer = Buffer::empty(bounds);
    let theme = TundraTheme::default();
    capture.set_group("page", "page", bounds, true);
    let mut background = Button::new("delete", "Delete");
    background.set_focused(true);
    background.render(Rect::new(1, 1, 12, 3), &mut buffer, &theme);
    capture.set_group("menu", "dialog", Rect::new(20, 4, 20, 6), false);
    let mut menu = ContextMenu::new("more", vec![ContextMenuItem::new("open", "Open")]);
    menu.open();
    menu.render(Rect::new(20, 4, 20, 6), &mut buffer, &theme);
    let snapshot = capture.finish(&buffer);
    let background = find(&snapshot, "/delete");
    assert!(!background.actionable && !background.focused);
    assert!(background.enabled);
    assert!(background.text.contains("Delete"));
    let item = find(&snapshot, "/more/more.items/open");
    assert!(item.actionable && item.focused);
}

#[test]
fn canvas_projection_clips_rows_and_disables_partly_visible_actions() {
    let bounds = Rect::new(0, 0, 40, 20);
    let capture = FrameCapture::begin(bounds, "setup");
    capture.set_group("page", "page", bounds, false);
    let mut virtual_buffer = Buffer::empty(Rect::new(0, 0, 30, 30));
    let theme = TundraTheme::default();
    {
        let _projection = ui::automation::transform(5, -3, Rect::new(5, 4, 25, 8));
        Button::new("visible", "Visible").render(
            Rect::new(2, 8, 10, 3),
            &mut virtual_buffer,
            &theme,
        );
        Button::new("partial", "Partial").render(
            Rect::new(2, 6, 10, 3),
            &mut virtual_buffer,
            &theme,
        );
        Button::new("hidden", "Hidden").render(Rect::new(2, 1, 10, 3), &mut virtual_buffer, &theme);
    }
    let snapshot = capture.finish(&Buffer::empty(bounds));
    let visible = find(&snapshot, "/visible");
    assert_eq!(
        visible.rect,
        shell_control::Rect {
            x: 7,
            y: 5,
            width: 10,
            height: 3
        }
    );
    assert!(visible.actionable);
    assert!(!find(&snapshot, "/partial").actionable);
    assert!(
        !snapshot
            .nodes
            .iter()
            .any(|node| node.id.ends_with("/hidden"))
    );
}

#[test]
fn management_password_and_actual_table_cells_are_exported() {
    let bounds = Rect::new(0, 0, 120, 40);
    let secret = "never-export-this";
    let model = ui::ManagementViewModel {
        scope_id: "users".into(),
        title: "Users".into(),
        columns: vec!["Name".into(), "ID".into()],
        rows: vec![vec!["alice".into(), "1000".into()]],
        form: Some(ui::ManagementForm {
            identity: "create-user".into(),
            title: "Create user".into(),
            fields: vec![ui::ManagementFormField {
                id: "password".into(),
                label: "Password".into(),
                value: secret.into(),
                secret: true,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let capture = FrameCapture::begin(bounds, "users");
    let mut terminal = Terminal::new(TestBackend::new(bounds.width, bounds.height)).unwrap();
    terminal
        .draw(|frame| {
            capture.set_group("page", "page", bounds, true);
            ui::render_management_content(frame, bounds, &model, &RenderContext::default());
            capture.set_group("form", "dialog", bounds, false);
            ui::render_management_overlay(frame, bounds, &model, &RenderContext::default());
        })
        .unwrap();
    let snapshot = capture.finish(terminal.backend().buffer());
    assert_secret_absent(&snapshot, secret);
    assert!(
        snapshot
            .nodes
            .iter()
            .any(|node| node.role == "cell" && node.name == "alice")
    );
    assert!(
        snapshot
            .nodes
            .iter()
            .any(|node| node.role == "textbox" && node.sensitive && node.focused)
    );
    assert!(!find(&snapshot, "/management.rows.users/row.0/select").actionable);
}

#[test]
fn aa_secret_is_hidden_while_real_terminal_text_and_wide_characters_remain_visible() {
    let secret = "aa-secret-password";
    let bounds = Rect::new(0, 0, 120, 40);
    let mut terminal_output = ui::CommandLineTerminalSnapshot::blank(60, 4);
    terminal_output.cells[0].symbol = "中".into();
    terminal_output.cells[2].symbol = "文".into();
    terminal_output.cells[4].symbol = "A".into();
    let model = ui::AutoAdminViewModel {
        description: "Run task".into(),
        status: "Waiting".into(),
        confirming: false,
        finished: false,
        add_to_launcher: false,
        approve_selected: false,
        button_focus: None,
        scroll: 0,
        input: Some(secret.into()),
        choices: None,
        body: Default::default(),
        input_sensitive: true,
        input_editing: Default::default(),
        terminal: std::sync::Arc::new(terminal_output),
        stop: Default::default(),
        can_kill: false,
        can_stop: true,
    };
    let capture = FrameCapture::begin(bounds, "users");
    capture.set_group("authorization", "dialog", bounds, false);
    let mut terminal = Terminal::new(TestBackend::new(bounds.width, bounds.height)).unwrap();
    terminal
        .draw(|frame| ui::render_auto_admin(frame, bounds, &model, &RenderContext::default()))
        .unwrap();
    let snapshot = capture.finish(terminal.backend().buffer());
    assert_secret_absent(&snapshot, secret);
    assert!(find(&snapshot, "/aa/aa.input").sensitive);
    assert!(find(&snapshot, "/aa/terminal").text.contains("中文A"));
    assert!(snapshot.lines.iter().any(|line| line.contains("中文A")));
    assert!(!snapshot.lines.iter().any(|line| line.contains("中 文 A")));
}

#[test]
fn native_vim_canvas_exports_its_visible_terminal_and_obeys_group_blocking() {
    let bounds = Rect::new(0, 0, 80, 24);
    let area = Rect::new(3, 2, 60, 18);
    let canvas = ui::editor_vim_terminal_area(area);
    let mut output = ui::CommandLineTerminalSnapshot::blank(canvas.width + 8, canvas.height + 1);
    write_terminal_line(&mut output, 0, "中文A native Vim");
    write_terminal_line(&mut output, 1, "E486: Pattern not found: missing");
    write_terminal_line(
        &mut output,
        canvas.height - 2,
        "-- INSERT --                 3,5",
    );
    write_terminal_line(&mut output, canvas.height - 1, ":%s/old/new/g");
    write_terminal_line(&mut output, canvas.height, "hidden terminal row");
    output.mouse_reporting = true;
    output.controls = [ui::TerminalControl {
        role: "editor".into(),
        focused: true,
        ..reported_control("edit", Rect::new(1, 3, 7, 2))
    }]
    .into();
    output.set_cell(
        canvas.width,
        0,
        ui::CommandLineCell {
            symbol: "X".into(),
            ..Default::default()
        },
    );
    let cursor_column = 12;
    let cursor_row = canvas.height - 1;
    let cursor_index =
        usize::from(cursor_row) * usize::from(output.columns) + usize::from(cursor_column);
    output.cells[cursor_index].cursor = true;
    let mut model = ui::EditorViewModel::source("host.txt", "hidden host document");
    model.status_message = Some("hidden host status".into());
    model.vim_terminal = Some(std::sync::Arc::new(output));

    for blocked in [false, true] {
        let capture = FrameCapture::begin(bounds, "editor");
        capture.set_group("page", "page", area, blocked);
        let mut terminal = Terminal::new(TestBackend::new(bounds.width, bounds.height)).unwrap();
        let mut layout = None;
        terminal
            .draw(|frame| {
                layout = Some(ui::render_editor_contextual(
                    frame,
                    area,
                    &model,
                    &RenderContext::default(),
                ));
            })
            .unwrap();
        let snapshot = capture.finish(terminal.backend().buffer());
        let native = find(&snapshot, "/terminal");
        assert_eq!(native.id, "page/terminal");
        assert_eq!(native.role, "terminal");
        assert_eq!(
            (
                native.rect.x,
                native.rect.y,
                native.rect.width,
                native.rect.height
            ),
            (canvas.x, canvas.y, canvas.width, canvas.height)
        );
        assert!(native.enabled);
        assert_eq!(native.focused, !blocked);
        assert_eq!(native.actionable, !blocked);
        assert_eq!(
            native.actions,
            if blocked {
                Vec::<String>::new()
            } else {
                ["click", "text", "key", "scroll"]
                    .map(String::from)
                    .to_vec()
            }
        );
        for text in [
            "中文A native Vim",
            "E486: Pattern not found: missing",
            "-- INSERT --",
            ":%s/old/new/g",
        ] {
            assert!(
                native.text.contains(text),
                "missing {text}: {}",
                native.text
            );
            assert!(snapshot.lines.iter().any(|line| line.contains(text)));
        }
        assert_eq!(
            native.text.lines().nth(1),
            Some("E486: Pattern not found: missing")
        );
        for hidden in [
            "中 文 A",
            "hidden terminal row",
            "hidden host document",
            "hidden host status",
        ] {
            assert!(!snapshot.lines.join("\n").contains(hidden));
        }
        assert!(!native.text.contains('X'));
        let edit = find(&snapshot, "/terminal/control.edit");
        assert_eq!(edit.parent.as_deref(), Some(native.id.as_str()));
        assert_eq!(edit.role, "editor");
        assert_eq!((edit.rect.x, edit.rect.y), (canvas.x + 1, canvas.y + 3));
        assert_eq!((edit.actionable, edit.focused), (!blocked, !blocked));
        assert!(
            !snapshot
                .nodes
                .iter()
                .any(|node| node.id.ends_with("/editor.document"))
        );
        let toggle = find(&snapshot, "/editor.vim-toggle");
        assert!(toggle.text.contains("F8"));
        assert_eq!(toggle.actionable, !blocked);
        assert!(toggle.rect.y + toggle.rect.height <= native.rect.y);
        assert_eq!(layout.unwrap().canvas, canvas);
        assert_eq!(
            terminal.get_cursor_position().unwrap(),
            (canvas.x + cursor_column, canvas.y + cursor_row).into()
        );
    }
}

#[test]
fn command_line_projects_live_cells_and_masks_sensitive_names_and_text() {
    let bounds = Rect::new(0, 0, 32, 10);
    let area = Rect::new(3, 2, 12, 4);
    let mut output = ui::CommandLineTerminalSnapshot::blank(14, 5);
    write_terminal_line(&mut output, 0, " Open     more");
    write_terminal_line(&mut output, 1, "         Right");
    write_terminal_line(&mut output, 2, "   secret!");
    output.scrollback_rows = 5;
    output.mouse_reporting = true;
    output.controls = [
        ui::TerminalControl {
            name: "Open file".into(),
            focused: true,
            ..reported_control("open", Rect::new(1, 0, 4, 1))
        },
        reported_control("partial", Rect::new(9, 1, 5, 1)),
        reported_control("scrollbar", Rect::new(11, 0, 1, 1)),
        reported_control("process-message", Rect::new(0, 3, 2, 1)),
        ui::TerminalControl {
            enabled: false,
            focused: true,
            ..reported_control("disabled", Rect::new(0, 1, 1, 1))
        },
        ui::TerminalControl {
            name: "secret!".into(),
            sensitive: true,
            role: "textbox".into(),
            ..reported_control("password", Rect::new(3, 2, 7, 1))
        },
    ]
    .into();
    output.sensitive_regions = [Rect::new(3, 2, 7, 1)].into();

    for (blocked, mouse_reporting, offset, exited) in [
        (false, true, 0, false),
        (true, true, 0, false),
        (false, false, 0, false),
        (false, true, 3, false),
        (false, true, 0, true),
    ] {
        let mut visible = output.clone();
        visible.mouse_reporting = mouse_reporting;
        visible.scrollback_offset = offset;
        let mut model = ui::CommandLineViewModel::new(visible);
        model.message = Some("Terminal status".into());
        if exited {
            model.process_state = ui::CommandLineProcessState::Exited { code: 0 };
        }
        let capture = FrameCapture::begin(bounds, "command_line");
        capture.set_group("page", "page", area, blocked);
        let mut terminal = Terminal::new(TestBackend::new(bounds.width, bounds.height)).unwrap();
        terminal
            .draw(|frame| {
                ui::render_command_line_content(
                    frame,
                    area,
                    Some(area),
                    &model,
                    &RenderContext::default(),
                );
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(area.x + 3, area.y + 2)].symbol(), "s");
        let snapshot = capture.finish(buffer);
        assert_secret_absent(&snapshot, "secret!");
        assert!(snapshot.lines.iter().any(|line| line.contains("*******")));
        if offset != 0 {
            assert!(
                !snapshot
                    .nodes
                    .iter()
                    .any(|node| node.id.contains("/control."))
            );
            continue;
        }
        let open = find(&snapshot, "/terminal/control.open");
        assert_eq!(open.parent.as_deref(), Some("page/terminal"));
        assert_eq!(open.name, "Open file");
        assert_eq!(open.text, "Open");
        assert_eq!((open.rect.x, open.rect.y), (area.x + 1, area.y));
        assert_eq!(open.focused, !blocked && !exited);
        assert_eq!(open.actionable, !blocked && !exited && mouse_reporting);
        assert_eq!(
            open.actions,
            if open.actionable {
                vec!["click"]
            } else {
                vec![]
            }
        );
        let partial = find(&snapshot, "/terminal/control.partial");
        assert_eq!((partial.rect.width, partial.text.as_str()), (2, "Ri"));
        assert!(!partial.actionable);
        let disabled = find(&snapshot, "/terminal/control.disabled");
        assert!(!disabled.enabled && !disabled.focused && !disabled.actionable);
        let password = find(&snapshot, "/terminal/control.password");
        assert!(password.sensitive && password.name.is_empty());
        assert_eq!(password.text, "••••");
        for hidden in ["control.scrollbar", "control.process-message"] {
            assert!(!snapshot.nodes.iter().any(|node| node.id.ends_with(hidden)));
        }
    }
}

#[test]
fn script_source_and_output_reports_use_separate_ids_and_input_focus() {
    use app::script::{ScriptState, ScriptStatus};
    let bounds = Rect::new(0, 0, 140, 36);
    let mut output = ui::CommandLineTerminalSnapshot::blank(4, 4);
    output.mouse_reporting = true;
    output.controls = [ui::TerminalControl {
        focused: true,
        ..reported_control("same", Rect::new(0, 0, 4, 1))
    }]
    .into();
    let output = std::sync::Arc::new(output);
    let mut editor = ui::EditorViewModel::source("test.sh", "#!/bin/sh");
    editor.vim_terminal = Some(output.clone());
    let mut script = ui::ScriptViewModel::new(editor, ScriptState::default());
    script.state.status = ScriptStatus::Running;
    script.output = Some(output);
    for focus in [ui::ScriptPane::Source, ui::ScriptPane::Output] {
        script.focus = focus;
        let capture = FrameCapture::begin(bounds, "script");
        capture.set_group("page", "page", bounds, false);
        let mut terminal = Terminal::new(TestBackend::new(bounds.width, bounds.height)).unwrap();
        let mut layout = None;
        terminal
            .draw(|frame| {
                layout = Some(ui::render_script_contextual(
                    frame,
                    bounds,
                    &script,
                    &RenderContext::default(),
                ));
            })
            .unwrap();
        let layout = layout.unwrap();
        let snapshot = capture.finish(terminal.backend().buffer());
        let source = find(&snapshot, "/terminal/control.same");
        let output = find(&snapshot, "/script-output/control.same");
        assert_eq!(source.parent.as_deref(), Some("page/terminal"));
        assert_eq!(output.parent.as_deref(), Some("page/terminal.2"));
        assert_eq!(
            (output.rect.x, output.rect.y),
            (layout.output_area.x, layout.output_area.y)
        );
        assert_eq!(
            (source.focused, source.actionable),
            (
                focus == ui::ScriptPane::Source,
                focus == ui::ScriptPane::Source
            )
        );
        assert_eq!(
            (output.focused, output.actionable),
            (
                focus == ui::ScriptPane::Output,
                focus == ui::ScriptPane::Output
            )
        );
    }
}

#[test]
fn ending_or_aborting_a_frame_stops_capture() {
    assert!(!ui::automation::enabled());
    let frame = FrameCapture::begin(Rect::new(0, 0, 2, 2), "home");
    assert!(ui::automation::enabled());
    drop(frame);
    assert!(!ui::automation::enabled());
}

#[test]
fn settings_checkbox_reports_the_saved_value_separately_from_focus() {
    let bounds = Rect::new(0, 0, 120, 40);
    for (label, checked) in [("已开启", true), ("Disabled", false)] {
        let model = ui::SettingsViewModel {
            categories: &ui::SettingsCategory::ALL,
            focus: Default::default(),
            form_selected: 0,
            form_interaction: Default::default(),
            selected_application: Default::default(),
            selected_category: ui::SettingsCategory::System,
            selected_field: ui::SettingsField::AutomationEnabled,
            cards: vec![ui::SettingsCardViewModel::new(
                "Control",
                vec![
                    ui::SettingsItemViewModel::new(
                        ui::SettingsField::AutomationEnabled,
                        "Allow external control",
                        label,
                        "",
                        ui::SettingsControlKind::Toggle,
                    )
                    .checked(checked),
                ],
            )],
            status: String::new(),
            locked_message: None,
            scroll_offset: 0,
            animation_editor: None,
            number_editor: None,
            picker: None,
            color_editor: None,
            weather_location_editor: None,
            file_extensions_editor: None,
            time_sync_server_editor: None,
            update: None,
        };
        let capture = FrameCapture::begin(bounds, "settings");
        capture.set_group("page", "page", bounds, false);
        let mut terminal = Terminal::new(TestBackend::new(bounds.width, bounds.height)).unwrap();
        terminal
            .draw(|frame| {
                ui::render_settings_content(
                    frame,
                    &ui::settings_layout(bounds, &model),
                    &model,
                    &RenderContext::default(),
                )
            })
            .unwrap();
        let snapshot = capture.finish(terminal.backend().buffer());
        let checkbox = find(&snapshot, "/settings.field.automationenabled");
        assert_eq!(checkbox.role, "checkbox");
        assert_eq!(checkbox.name, "Allow external control");
        assert_eq!(checkbox.selected, checked);
        assert!(checkbox.focused);
    }
}

#[test]
fn graphics_protocol_bytes_are_not_exported_as_visible_text() {
    let bounds = Rect::new(0, 0, 12, 2);
    let capture = FrameCapture::begin(bounds, "editor");
    let mut buffer = Buffer::empty(bounds);
    buffer[(0, 0)]
        .set_symbol("\x1b_GAAAA\x1b\\")
        .set_diff_option(ratatui::buffer::CellDiffOption::ForcedWidth(
            std::num::NonZeroU16::new(5).unwrap(),
        ));
    buffer[(5, 0)].set_symbol("Z");
    let snapshot = capture.finish(&buffer);
    assert_eq!(snapshot.lines[0], "     Z");
    for node in &snapshot.nodes {
        assert!(!node.name.contains('\u{1b}') && !node.text.contains('\u{1b}'));
    }
}
