use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};
use ui::components::{
    Button, CommandPalette, CommandPaletteCommand, ComponentEvent, ComponentId, ContextMenu,
    ContextMenuItem, Dialog, DialogAction, InputEvent, Key, List, ListItem, MouseButton, TabItem,
    Tabs, TextInput,
};
use ui::{InputPhase, KeyModifiers, MouseEvent, TundraTheme};

#[test]
fn text_input_exposes_unicode_selection_without_inserting_clipboard_shortcuts() {
    let mut input = TextInput::new("name");
    input.set_value("中文.txt");
    input.set_cursor(2);
    input.set_selection_anchor(Some(0));
    input.set_focused(true);
    assert_eq!(input.selected_text().as_deref(), Some("中文"));
    input.handle_event(
        InputEvent::Key(ui::KeyInput::with_modifiers(
            Key::Char('c'),
            KeyModifiers::CTRL,
        )),
        Rect::default(),
    );
    assert_eq!(input.value(), "中文.txt");
    assert_eq!(input.selected_text().as_deref(), Some("中文"));
    input.handle_event(InputEvent::Paste("new".into()), Rect::default());
    assert_eq!(input.value(), "new.txt");
    assert_eq!(input.selected_text(), None);
}

#[test]
fn cut_requires_a_successful_clipboard_write_and_secrets_cannot_be_copied() {
    use std::{cell::RefCell, io, rc::Rc};
    use ui::components::{TextClipboard, with_text_clipboard};

    struct Clipboard(Option<Rc<RefCell<String>>>);
    impl TextClipboard for Clipboard {
        fn read(&self) -> io::Result<String> {
            Ok(self.0.as_ref().unwrap().borrow().clone())
        }
        fn write(&self, text: String) -> io::Result<()> {
            let memory = self.0.as_ref().ok_or(io::ErrorKind::BrokenPipe)?;
            memory.replace(text);
            Ok(())
        }
    }

    let mut input = TextInput::new("name");
    input.set_value("e\u{301}中文🙂.txt");
    input.set_focused(true);
    input.set_cursor(5);
    input.set_selection_anchor(Some(0));
    let shortcut = |character| {
        InputEvent::Key(ui::KeyInput::with_modifiers(
            Key::Char(character),
            KeyModifiers::CTRL,
        ))
    };
    let area = Rect::default();
    let (_, error) =
        with_text_clipboard(Clipboard(None), || input.handle_event(shortcut('x'), area));
    assert_eq!(error.unwrap().kind(), io::ErrorKind::BrokenPipe);
    assert_eq!(input.value(), "e\u{301}中文🙂.txt");
    assert_eq!(input.selected_text().as_deref(), Some("e\u{301}中文🙂"));

    let text = Rc::new(RefCell::new(String::new()));
    let (_, error) = with_text_clipboard(Clipboard(Some(text.clone())), || {
        input.handle_event(shortcut('x'), area);
        assert_eq!(input.value(), ".txt");
        assert_eq!(*text.borrow(), "e\u{301}中文🙂");
        input.handle_event(InputEvent::Paste("external".into()), area);
        input.handle_event(shortcut('v'), area);
        assert_eq!(input.value(), "externale\u{301}中文🙂.txt");
        let mut secret = TextInput::new("password").with_sensitive(true);
        secret.set_value("secret");
        secret.set_focused(true);
        secret.set_selection_anchor(Some(0));
        secret.handle_event(shortcut('c'), area);
        secret.handle_event(shortcut('x'), area);
        assert_eq!(secret.value(), "secret");
        assert_eq!(*text.borrow(), "e\u{301}中文🙂");
    });
    assert!(error.is_none());
}

#[test]
fn overflowing_scrollbars_keep_drag_travel_on_short_tracks() {
    use ui::components::{Scrollbar, ScrollbarOrientation};
    let vertical = Rect::new(4, 5, 1, 3);
    assert_eq!(Scrollbar::new(4, 3, 0).thumb_range(vertical), (0, 2));
    assert_eq!(Scrollbar::new(4, 3, 1).thumb_range(vertical), (1, 2));
    let horizontal = Rect::new(4, 5, 3, 1);
    assert_eq!(
        Scrollbar::new(4, 3, 1)
            .orientation(ScrollbarOrientation::HorizontalBottom)
            .thumb_range(horizontal),
        (1, 2)
    );
    assert_eq!(Scrollbar::new(3, 3, 0).thumb_range(vertical), (0, 0));
}

#[test]
fn button_keyboard_and_mouse_activate_the_same_component() {
    let mut button = Button::new("save", "Save");
    let area = Rect::new(0, 0, 12, 3);

    button.set_focused(true);
    assert_eq!(
        button.handle_event(InputEvent::key(Key::Enter), area),
        ComponentEvent::Activated(ComponentId::new("save"))
    );

    assert_eq!(
        button.handle_event(
            InputEvent::mouse(MouseEvent::down(2, 1, MouseButton::Left)),
            area
        ),
        ComponentEvent::FocusRequested(ComponentId::new("save"))
    );
    assert!(button.state.active);

    assert_eq!(
        button.handle_event(
            InputEvent::mouse(MouseEvent::up(2, 1, MouseButton::Left)),
            area
        ),
        ComponentEvent::Activated(ComponentId::new("save"))
    );
    assert!(!button.state.active);

    let mut buffer = Buffer::empty(area);
    button.render(area, &mut buffer, &TundraTheme::default());
    assert_regular_weight_vertical_border(&buffer, area);
    assert!(buffer_text(&buffer).contains("Save"));
    assert!(!buffer_text(&buffer).contains("[Save]"));
}

#[test]
fn literal_button_labels_preserve_text_width_and_shared_interaction_styles() {
    let area = Rect::new(0, 0, 16, 3);
    let theme = TundraTheme::default().with_accent_color(Color::Rgb(100, 180, 230));
    assert_eq!(Button::new("key", "Q").rendered_label_width(), 1);
    assert_eq!(
        Button::new("key", "Q")
            .with_bracketed_label(true)
            .rendered_label_width(),
        3
    );
    for label in ["Q", "[", "]", "Shift*", "界"] {
        let mut button = Button::new("key", label).with_bracketed_label(false);
        assert_eq!(
            button.rendered_label_width(),
            if label == "界" { 2 } else { label.len() }
        );
        for borderless in [false, true] {
            for (focused, hovered, pressed, disabled, expected) in [
                (false, false, false, false, theme.foreground),
                (true, false, false, false, theme.accent_color),
                (false, true, false, false, theme.accent_color),
                (false, true, true, false, theme.button_pressed_color()),
                (true, true, true, true, Color::DarkGray),
            ] {
                button.state.focused = focused;
                button.state.hovered = hovered;
                button.state.active = pressed;
                button.state.disabled = disabled;
                let mut buffer = Buffer::empty(area);
                if borderless {
                    button.render_borderless(area, &mut buffer, &theme);
                } else {
                    button.render(area, &mut buffer, &theme);
                }
                let row = u16::from(!borderless);
                let inner = if borderless {
                    area
                } else {
                    Rect::new(1, row, 14, 1)
                };
                let rendered = (inner.x..inner.right())
                    .map(|x| buffer[(x, row)].symbol())
                    .collect::<String>();
                assert_eq!(rendered.trim(), label);
                let first = label.chars().next().unwrap().to_string();
                assert_eq!(
                    buffer
                        .content()
                        .iter()
                        .find(|cell| cell.symbol() == first)
                        .unwrap()
                        .fg,
                    expected
                );
            }
        }
    }
}

#[test]
fn list_supports_keyboard_selection_mouse_selection_and_activation() {
    let mut list = List::new(
        "files",
        vec![
            ListItem::new("a", "Alpha"),
            ListItem::new("b", "Beta"),
            ListItem::new("c", "Gamma"),
        ],
    )
    .titled("Files");
    let area = Rect::new(0, 0, 20, 5);

    list.set_focused(true);
    assert_eq!(
        list.handle_event(InputEvent::key(Key::Down), area),
        ComponentEvent::Selected(ComponentId::new("files"), 1)
    );
    assert_eq!(list.selected_index(), Some(1));

    assert_eq!(
        list.handle_event(
            InputEvent::mouse(MouseEvent::click(1, 3, MouseButton::Left)),
            area
        ),
        ComponentEvent::Selected(ComponentId::new("files"), 2)
    );
    assert_eq!(list.selected_index(), Some(2));

    assert_eq!(
        list.handle_event(
            InputEvent::mouse(MouseEvent::double_click(1, 3, MouseButton::Left)),
            area
        ),
        ComponentEvent::Activated(ComponentId::new("c"))
    );

    let mut buffer = Buffer::empty(area);
    list.render(area, &mut buffer, &TundraTheme::default());
}

#[test]
fn list_keeps_distant_selection_visible_and_hit_testing_uses_the_same_viewport() {
    let mut list = List::new(
        "scrolling",
        ["Alpha", "Beta", "Gamma", "Delta", "Epsilon", "Zeta"]
            .into_iter()
            .enumerate()
            .map(|(index, label)| ListItem::new(index.to_string(), label))
            .collect(),
    );
    let area = Rect::new(0, 0, 16, 4);
    list.set_focused(true);
    list.set_selected(Some(5));

    let mut buffer = Buffer::empty(area);
    list.render(area, &mut buffer, &TundraTheme::default());
    let visible = buffer
        .content
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>();
    assert!(visible.contains("Epsilon"));
    assert!(visible.contains("Zeta"));
    assert!(!visible.contains("Alpha"));

    assert_eq!(
        list.handle_event(
            InputEvent::mouse(MouseEvent::click(1, 1, MouseButton::Left)),
            area,
        ),
        ComponentEvent::Selected(ComponentId::new("scrolling"), 4)
    );
}

#[test]
fn text_input_edits_text_and_maps_mouse_clicks_to_cursor_positions() {
    let mut input = TextInput::new("query").with_placeholder("Search");
    let area = Rect::new(0, 0, 16, 3);

    input.set_focused(true);
    assert_eq!(
        input.handle_event(InputEvent::key(Key::Char('a')), area),
        ComponentEvent::Changed(ComponentId::new("query"))
    );
    input.handle_event(InputEvent::key(Key::Char('b')), area);
    input.handle_event(InputEvent::key(Key::Left), area);
    input.handle_event(InputEvent::key(Key::Char('x')), area);
    assert_eq!(input.value(), "axb");

    input.handle_event(InputEvent::key(Key::Backspace), area);
    assert_eq!(input.value(), "ab");

    assert_eq!(
        input.handle_event(
            InputEvent::mouse(MouseEvent::click(2, 1, MouseButton::Left)),
            area
        ),
        ComponentEvent::FocusRequested(ComponentId::new("query"))
    );
    assert_eq!(input.cursor(), 1);

    assert_eq!(
        input.handle_event(InputEvent::key(Key::Enter), area),
        ComponentEvent::Activated(ComponentId::new("query"))
    );

    let mut buffer = Buffer::empty(area);
    input.render(area, &mut buffer, &TundraTheme::default());
    assert_regular_weight_vertical_border(&buffer, area);
}

#[test]
fn focused_text_input_keeps_accent_and_blinks_only_the_cursor() {
    use ratatui::style::Modifier;
    let area = Rect::new(0, 0, 12, 3);
    let theme = TundraTheme::default();
    let mut input = TextInput::new("dialog.input");
    input.set_value("中文");
    input.set_focused(true);
    let mut buffer = Buffer::empty(area);
    input.render(area, &mut buffer, &theme);
    assert_eq!(buffer[(1, 1)].fg, theme.accent_color);
    assert_eq!(buffer[(0, 0)].fg, theme.accent_color);
    assert_eq!(buffer[(5, 1)].symbol(), "_");
    assert!(buffer[(5, 1)].modifier.contains(Modifier::SLOW_BLINK));
    assert!(!buffer[(1, 1)].modifier.contains(Modifier::SLOW_BLINK));
    input.set_focused(false);
    input.render(area, &mut buffer, &theme);
    assert!(
        buffer
            .content
            .iter()
            .all(|cell| !cell.modifier.contains(Modifier::SLOW_BLINK))
    );
}

#[test]
fn focused_empty_text_input_can_keep_placeholder_without_overlapping_cursor() {
    let area = Rect::new(0, 0, 18, 3);
    let theme = TundraTheme::default();
    let mut input = TextInput::new("query")
        .with_placeholder("Search")
        .with_cursor_symbol("_")
        .with_placeholder_when_focused(true);
    input.set_focused(true);

    let mut buffer = Buffer::empty(area);
    input.render(area, &mut buffer, &theme);

    let rendered = (1..=6)
        .map(|x| buffer.cell((x, 1)).expect("placeholder cell").symbol())
        .collect::<String>();
    assert_eq!(rendered, "Search");
    assert_eq!(
        buffer.cell((1, 1)).expect("placeholder cell").fg,
        theme.muted
    );
    assert!(buffer.content.iter().all(|cell| cell.symbol() != "_"));
}

#[test]
fn text_input_mouse_cursor_uses_terminal_columns_for_wide_characters() {
    let area = Rect::new(0, 0, 16, 3);
    let mut input = TextInput::new("query");
    input.set_value("界a");

    input.handle_event(
        InputEvent::mouse(MouseEvent::click(2, 1, MouseButton::Left)),
        area,
    );
    assert_eq!(
        input.cursor(),
        0,
        "the trailing cell is inside the wide glyph"
    );

    input.handle_event(
        InputEvent::mouse(MouseEvent::click(3, 1, MouseButton::Left)),
        area,
    );
    assert_eq!(
        input.cursor(),
        1,
        "the next terminal column follows the glyph"
    );

    let mut buffer = Buffer::empty(area);
    input.render(area, &mut buffer, &TundraTheme::default());
    assert_eq!(
        buffer
            .cell((3, 1))
            .expect("cursor after wide glyph")
            .symbol(),
        "_"
    );
}

fn assert_regular_weight_vertical_border(buffer: &Buffer, area: Rect) {
    let right = area.right().saturating_sub(1);
    for y in area.y.saturating_add(1)..area.bottom().saturating_sub(1) {
        for x in [area.x, right] {
            let cell = buffer.cell((x, y)).expect("vertical border cell");
            assert_eq!(cell.symbol(), "│", "border at ({x}, {y}) must stay solid");
            assert!(
                !cell
                    .modifier
                    .intersects(Modifier::BOLD | Modifier::UNDERLINED),
                "border at ({x}, {y}) must keep text focus modifiers off its glyphs"
            );
        }
    }
}

fn buffer_text(buffer: &Buffer) -> String {
    buffer.content.iter().map(|cell| cell.symbol()).collect()
}

#[test]
fn dialog_is_modal_and_activates_selected_actions() {
    let mut dialog = Dialog::new(
        "confirm",
        "Confirm",
        "Apply changes?",
        vec![
            DialogAction::new("ok", "OK"),
            DialogAction::new("cancel", "Cancel"),
        ],
    );
    let area = Rect::new(2, 2, 28, 7);

    dialog.open();
    assert_eq!(
        dialog.handle_event(
            InputEvent::mouse(MouseEvent::click(0, 0, MouseButton::Left)),
            area
        ),
        ComponentEvent::Consumed
    );
    assert!(dialog.open);

    assert_eq!(
        dialog.handle_event(InputEvent::key(Key::Tab), area),
        ComponentEvent::Selected(ComponentId::new("confirm"), 1)
    );
    assert_eq!(dialog.selected_action_index(), Some(1));
    assert_eq!(
        dialog.handle_event(InputEvent::key(Key::Enter), area),
        ComponentEvent::Activated(ComponentId::new("cancel"))
    );

    let mut buffer = Buffer::empty(Rect::new(0, 0, 32, 10));
    dialog.render(area, &mut buffer, &TundraTheme::default());
}

#[test]
fn narrow_dialog_wraps_body_and_keeps_both_actions_visible() {
    let mut dialog = Dialog::new(
        "confirm",
        "Confirm",
        "A long confirmation message wraps onto the next row.",
        vec![
            DialogAction::new("save", "Save changes"),
            DialogAction::new("cancel", "Cancel"),
        ],
    );
    dialog.open();
    let area = Rect::new(0, 0, 22, 8);
    let actions = dialog.action_areas(area);
    assert_eq!(actions.len(), 2);
    assert_ne!(actions[0].1.y, actions[1].1.y);
    assert!(actions[0].1.intersection(actions[1].1).is_empty());
    let mut buffer = Buffer::empty(area);
    dialog.render(area, &mut buffer, &TundraTheme::default());
    let screen = buffer_text(&buffer);
    assert!(screen.contains("confirmation"));
    let cancel = actions.iter().find(|(index, _)| *index == 1).unwrap().1;
    assert_eq!(
        dialog.handle_event(
            InputEvent::mouse(MouseEvent::click(cancel.x, cancel.y, MouseButton::Left)),
            area
        ),
        ComponentEvent::Activated(ComponentId::new("cancel"))
    );
}

#[test]
fn dialog_actions_reuse_button_press_and_release_semantics() {
    let mut dialog = Dialog::new(
        "confirm",
        "Confirm",
        "Apply changes?",
        vec![DialogAction::new("ok", "OK")],
    );
    let area = Rect::new(0, 0, 20, 5);
    dialog.open();
    let button = dialog.action_areas(area)[0].1;

    assert_eq!(
        dialog.handle_event(
            InputEvent::mouse(MouseEvent::down(button.x, button.y, MouseButton::Left)),
            area,
        ),
        ComponentEvent::Changed(ComponentId::new("confirm"))
    );
    assert_eq!(
        dialog.handle_event(
            InputEvent::mouse(MouseEvent::up(button.x, button.y, MouseButton::Left)),
            area,
        ),
        ComponentEvent::Activated(ComponentId::new("ok"))
    );
}

#[test]
fn dialog_action_hit_testing_uses_terminal_width_for_wide_labels() {
    let mut dialog = Dialog::new(
        "confirm",
        "Confirm",
        "Apply changes?",
        vec![
            DialogAction::new("confirm-action", "确认"),
            DialogAction::new("cancel", "Cancel"),
        ],
    );
    let area = Rect::new(0, 0, 24, 5);
    dialog.open();
    let confirm = dialog
        .action_areas(area)
        .iter()
        .find(|(index, _)| *index == 0)
        .unwrap()
        .1;
    assert_eq!(confirm.width, 6);
    let mut buffer = Buffer::empty(area);
    dialog.render(area, &mut buffer, &TundraTheme::default());
    assert!((confirm.x..confirm.right()).any(|x| buffer[(x, confirm.y)].symbol() == "确"));

    assert_eq!(
        dialog.handle_event(
            InputEvent::mouse(MouseEvent::click(
                confirm.right() - 1,
                confirm.y,
                MouseButton::Left
            )),
            area,
        ),
        ComponentEvent::Activated(ComponentId::new("confirm-action"))
    );
}

#[test]
fn context_menu_activates_items_and_dismisses_on_outside_click() {
    let mut menu = ContextMenu::new(
        "menu",
        vec![
            ContextMenuItem::new("open", "Open"),
            ContextMenuItem::new("rename", "Rename"),
        ],
    );
    let area = Rect::new(5, 5, 12, 4);

    menu.open();
    assert_eq!(
        menu.handle_event(InputEvent::key(Key::Down), area),
        ComponentEvent::Selected(ComponentId::new("menu"), 1)
    );
    assert_eq!(
        menu.handle_event(InputEvent::key(Key::Enter), area),
        ComponentEvent::Activated(ComponentId::new("rename"))
    );
    assert!(!menu.open);

    menu.open();
    assert_eq!(
        menu.handle_event(
            InputEvent::mouse(MouseEvent::click(0, 0, MouseButton::Left)),
            area
        ),
        ComponentEvent::Dismissed(ComponentId::new("menu"))
    );
    assert!(!menu.open);

    let render_area = menu.preferred_area(5, 5, Rect::new(0, 0, 80, 24));
    menu.open();
    let mut buffer = Buffer::empty(Rect::new(0, 0, 80, 24));
    menu.render(render_area, &mut buffer, &TundraTheme::default());
}

#[test]
fn tabs_support_keyboard_and_mouse_selection() {
    let mut tabs = Tabs::new(
        "sections",
        vec![
            TabItem::new("home", "Home"),
            TabItem::new("files", "Files"),
            TabItem::new("settings", "Settings"),
        ],
    );
    let area = Rect::new(0, 0, 32, 3);

    tabs.set_focused(true);
    assert_eq!(
        tabs.handle_event(InputEvent::key(Key::Right), area),
        ComponentEvent::Selected(ComponentId::new("sections"), 1)
    );
    assert_eq!(tabs.selected_index(), Some(1));

    assert_eq!(
        tabs.handle_event(
            InputEvent::mouse(MouseEvent::click(14, 1, MouseButton::Left)),
            area
        ),
        ComponentEvent::Selected(ComponentId::new("sections"), 2)
    );
    assert_eq!(tabs.selected_index(), Some(2));

    let mut buffer = Buffer::empty(area);
    tabs.render(area, &mut buffer, &TundraTheme::default());
}

#[test]
fn borderless_tabs_expose_the_same_clipped_cell_geometry_as_pointer_input() {
    let mut tabs = Tabs::new(
        "sections",
        vec![TabItem::new("wide", "界面"), TabItem::new("files", "Files")],
    );
    tabs.set_selected(Some(1));
    let area = Rect::new(3, 2, 10, 1);
    let items = tabs.borderless_item_areas(area);

    assert_eq!(items, vec![Rect::new(3, 2, 6, 1), Rect::new(9, 2, 4, 1)]);
    assert_eq!(tabs.borderless_index_at(area, 8, 2), Some(0));
    assert_eq!(tabs.borderless_index_at(area, 9, 2), Some(1));
    assert_eq!(tabs.borderless_index_at(area, 12, 2), Some(1));
    assert_eq!(tabs.borderless_index_at(area, 13, 2), None);
    assert_eq!(
        tabs.handle_event_borderless(
            InputEvent::mouse(MouseEvent::click(8, 2, MouseButton::Left)),
            area,
        ),
        ComponentEvent::Selected(ComponentId::new("sections"), 0)
    );
}

#[test]
fn command_palette_filters_query_and_activates_selected_command() {
    let mut palette = CommandPalette::new(
        "commands",
        vec![
            CommandPaletteCommand::new("open", "Open File").with_keywords(["file", "explorer"]),
            CommandPaletteCommand::new("settings", "Open Settings")
                .with_hint("Configure TundraUX")
                .with_keywords(["preferences"]),
        ],
    );
    let area = Rect::new(1, 1, 40, 8);

    palette.open();
    palette.handle_event(InputEvent::key(Key::Char('s')), area);
    palette.handle_event(InputEvent::key(Key::Char('e')), area);
    palette.handle_event(InputEvent::key(Key::Char('t')), area);

    assert_eq!(palette.query(), "set");
    assert_eq!(
        palette.selected_command().map(|command| command.id.clone()),
        Some(ComponentId::new("settings"))
    );
    assert_eq!(
        palette.handle_event(InputEvent::key(Key::Enter), area),
        ComponentEvent::Activated(ComponentId::new("settings"))
    );
    assert!(!palette.open);

    palette.open();
    assert_eq!(
        palette.handle_event(
            InputEvent::mouse(MouseEvent::click(0, 0, MouseButton::Left)),
            area
        ),
        ComponentEvent::Dismissed(ComponentId::new("commands"))
    );

    palette.open();
    let mut buffer = Buffer::empty(Rect::new(0, 0, 44, 10));
    palette.render(area, &mut buffer, &TundraTheme::default());
}

#[test]
fn components_ignore_key_release_events() {
    let mut button = Button::new("save", "Save");
    button.set_focused(true);

    assert_eq!(
        button.handle_event(
            InputEvent::key_with_phase(Key::Enter, KeyModifiers::NONE, InputPhase::Release),
            Rect::new(0, 0, 12, 3),
        ),
        ComponentEvent::None
    );
}

#[test]
fn list_double_click_only_activates_the_enabled_row_under_the_pointer() {
    let area = Rect::new(1, 1, 20, 6);
    let mut list = List::new(
        "list",
        vec![
            ListItem::new("open", "Open"),
            ListItem::new("disabled", "Disabled").disabled(true),
        ],
    );
    for (x, y) in [(2, 3), (2, 4), (1, 1), (0, 0)] {
        let event = list.handle_event(
            InputEvent::mouse(MouseEvent::double_click(x, y, MouseButton::Left)),
            area,
        );
        assert!(
            !matches!(event, ComponentEvent::Activated(_)),
            "unexpected activation at {x},{y}"
        );
        assert_eq!(list.selected_index(), Some(0));
    }
}

#[test]
fn context_menu_disabled_or_empty_double_click_does_not_activate_previous_selection() {
    let area = Rect::new(1, 1, 20, 6);
    let mut menu = ContextMenu::new(
        "menu",
        vec![
            ContextMenuItem::new("open", "Open"),
            ContextMenuItem::new("disabled", "Disabled").disabled(true),
        ],
    );
    menu.open();
    for (x, y) in [(2, 3), (2, 4), (1, 1)] {
        let event = menu.handle_event(
            InputEvent::mouse(MouseEvent::double_click(x, y, MouseButton::Left)),
            area,
        );
        assert!(!matches!(event, ComponentEvent::Activated(_)));
        assert!(menu.open);
    }
}

#[test]
fn dialog_cancels_button_capture_after_outside_release_or_drag() {
    let area = Rect::new(1, 1, 20, 5);
    let mut dialog = Dialog::new(
        "confirm",
        "Confirm",
        "Apply?",
        vec![DialogAction::new("ok", "OK")],
    );
    dialog.open();
    let button = dialog.action_areas(area)[0].1;
    let point = (button.x, button.y);
    for kind in [
        ui::MouseEventKind::Up(MouseButton::Left),
        ui::MouseEventKind::Drag(MouseButton::Left),
    ] {
        dialog.handle_event(
            InputEvent::mouse(MouseEvent::down(point.0, point.1, MouseButton::Left)),
            area,
        );
        assert!(!matches!(
            dialog.handle_event(InputEvent::mouse(MouseEvent::new(0, 0, kind)), area),
            ComponentEvent::Activated(_)
        ));
        assert!(!matches!(
            dialog.handle_event(
                InputEvent::mouse(MouseEvent::up(point.0, point.1, MouseButton::Left)),
                area
            ),
            ComponentEvent::Activated(_)
        ));
    }
    dialog.handle_event(
        InputEvent::mouse(MouseEvent::down(point.0, point.1, MouseButton::Left)),
        area,
    );
    assert_eq!(
        dialog.handle_event(
            InputEvent::mouse(MouseEvent::up(point.0, point.1, MouseButton::Left)),
            area
        ),
        ComponentEvent::Activated(ComponentId::new("ok"))
    );
}

#[test]
fn context_menu_single_click_activates_even_the_already_selected_item() {
    for raw in [false, true] {
        for index in [0, 1] {
            let mut menu = ContextMenu::new(
                "menu",
                vec![
                    ContextMenuItem::new("open", "Open"),
                    ContextMenuItem::new("rename", "Rename"),
                ],
            );
            menu.open();
            let area = Rect::new(1, 1, 20, 4);
            let (x, y) = (area.right() - 1, 2 + index);
            let event = if raw {
                let press = menu.handle_event(
                    InputEvent::mouse(MouseEvent::down(x, y, MouseButton::Left)),
                    area,
                );
                assert_eq!(press, ComponentEvent::Changed(ComponentId::new("menu")));
                assert!(menu.open);
                menu.handle_event(
                    InputEvent::mouse(MouseEvent::up(x, y, MouseButton::Left)),
                    area,
                )
            } else {
                menu.handle_event(
                    InputEvent::mouse(MouseEvent::click(x, y, MouseButton::Left)),
                    area,
                )
            };
            assert_eq!(
                event,
                ComponentEvent::Activated(ComponentId::new(if index == 0 {
                    "open"
                } else {
                    "rename"
                }))
            );
            assert!(!menu.open);
        }
    }
}

#[test]
fn wheel_scrolling_a_menu_preserves_the_choice_and_clicks_the_visible_row() {
    let area = Rect::new(0, 0, 20, 4);
    let mut menu = ContextMenu::new(
        "choices",
        (0..6)
            .map(|i| ContextMenuItem::new(format!("item-{i}"), format!("Choice {i}")))
            .collect(),
    );
    menu.open();
    for _ in 0..3 {
        menu.handle_event(
            InputEvent::mouse(MouseEvent::new(
                1,
                1,
                ui::MouseEventKind::Scroll(ui::ScrollDirection::Down),
            )),
            area,
        );
    }
    assert_eq!(menu.selected_index(), Some(0));
    let mut buffer = Buffer::empty(area);
    menu.render(area, &mut buffer, &TundraTheme::default());
    let visible: String = buffer.content.iter().map(|cell| cell.symbol()).collect();
    assert!(visible.contains("Choice 3") && !visible.contains("Choice 0"));
    assert_eq!(
        menu.handle_event(
            InputEvent::mouse(MouseEvent::click(1, 1, MouseButton::Left)),
            area
        ),
        ComponentEvent::Activated("item-3".into())
    );
}

#[test]
fn context_menu_scrolls_long_lists_and_cancels_a_dragged_row_press() {
    let area = Rect::new(1, 1, 32, 7);
    let mut menu = ContextMenu::new(
        "more",
        (0..30)
            .map(|i| ContextMenuItem::new(format!("item-{i}"), format!("项目 {i}")))
            .collect(),
    );
    menu.open();
    assert_eq!(
        menu.handle_event(InputEvent::key(Key::End), area),
        ComponentEvent::Selected(ComponentId::new("more"), 29)
    );
    let x = area.right() - 1;
    let y = area.bottom() - 3;
    let press = || InputEvent::mouse(MouseEvent::down(x, y, MouseButton::Left));
    let release = || InputEvent::mouse(MouseEvent::up(x, y, MouseButton::Left));
    menu.handle_event(press(), area);
    menu.handle_event(
        InputEvent::mouse(MouseEvent::new(
            x,
            y - 1,
            ui::MouseEventKind::Drag(MouseButton::Left),
        )),
        area,
    );
    assert_eq!(menu.handle_event(release(), area), ComponentEvent::Consumed);
    assert!(menu.open);
    menu.handle_event(press(), area);
    assert_eq!(
        menu.handle_event(release(), area),
        ComponentEvent::Activated(ComponentId::new("item-28"))
    );
}

#[test]
fn disabled_buttons_remain_gray_without_emphasis_for_every_render_variant() {
    use ui::components::{ButtonFrame, ButtonRegion, ComponentState};
    use ui::{RenderCapabilities, RenderContext};
    let area = Rect::new(0, 0, 16, 3);
    for capabilities in [RenderCapabilities::default(), RenderCapabilities::ansi()] {
        for background in [Color::Black, Color::White] {
            let base = TundraTheme {
                background,
                muted: Color::Magenta,
                border_color: Color::Green,
                ..TundraTheme::default()
            };
            let mut theme = RenderContext::from_theme(&base, Default::default(), capabilities)
                .compatibility_theme();
            let region = ButtonRegion {
                id: "save".into(),
                area,
                disabled: true,
            };
            theme.buttons = Some(ButtonFrame::new(Some(region.clone()), Some(region), &theme));
            let canvas = theme.background;
            theme.background = Color::Yellow; // A local selected palette fill.
            let mut button = Button::new("save", "Save");
            button.state = ComponentState::default()
                .disabled(true)
                .focused(true)
                .hovered(true)
                .active(true)
                .selected(true);
            for variant in 0..3 {
                let mut buffer = Buffer::empty(area);
                buffer.set_style(
                    area,
                    ratatui::style::Style::default()
                        .add_modifier(Modifier::BOLD | Modifier::DIM | Modifier::REVERSED),
                );
                match variant {
                    0 => button.render(area, &mut buffer, &theme),
                    1 => button.render_borderless(area, &mut buffer, &theme),
                    _ => button.render_surface(area, &mut buffer, &theme),
                }
                for cell in buffer.content() {
                    assert_eq!(cell.fg, Color::DarkGray);
                    assert!(cell.modifier.is_empty());
                }
                assert_eq!(buffer[(0, 0)].bg, canvas);
            }
        }
    }
}

#[test]
fn disabling_a_pressed_button_cancels_activation_until_reenabled() {
    let area = Rect::new(0, 0, 12, 3);
    let mut button = Button::new("save", "Save");
    button.handle_event(
        InputEvent::mouse(MouseEvent::down(2, 1, MouseButton::Left)),
        area,
    );
    button.set_disabled(true);
    for event in [
        InputEvent::key(Key::Enter),
        InputEvent::key(Key::Space),
        InputEvent::mouse(MouseEvent::up(2, 1, MouseButton::Left)),
        InputEvent::mouse(MouseEvent::click(2, 1, MouseButton::Left)),
        InputEvent::mouse(MouseEvent::down(2, 1, MouseButton::Left)),
    ] {
        assert_eq!(button.handle_event(event, area), ComponentEvent::None);
        assert!(!button.state.active && !button.state.hovered);
    }
    button.set_disabled(false);
    assert_eq!(
        button.handle_event(
            InputEvent::mouse(MouseEvent::up(2, 1, MouseButton::Left)),
            area
        ),
        ComponentEvent::None
    );
    assert_eq!(
        button.handle_event(InputEvent::key(Key::Enter), area),
        ComponentEvent::Activated("save".into())
    );
}

#[test]
fn button_frame_uses_exact_rendered_rectangles_and_ignores_page_focus_as_hover() {
    use ui::components::{ButtonFrame, ButtonRegion};
    let area = Rect::new(3, 2, 14, 3);
    let theme = TundraTheme::default();
    let region = ButtonRegion {
        id: "save".into(),
        area,
        disabled: false,
    };
    let frame = ButtonFrame::new(Some(region.clone()), Some(region.clone()), &theme);
    let mut local_theme = theme.clone().with_accent_color(Color::Red);
    local_theme.buttons = Some(frame.clone());
    let mut buffer = Buffer::empty(Rect::new(0, 0, 30, 8));
    Button::new("save", "Save").render_surface(area, &mut buffer, &local_theme);
    assert_eq!(buffer[(area.x, area.y)].fg, theme.button_pressed_color());
    assert_eq!(frame.regions(), vec![region]);

    let frame = ButtonFrame::new(None, None, &theme);
    local_theme.buttons = Some(frame);
    let mut focused = Button::new("save", "Save");
    focused.state.hovered = true; // Legacy pages used focus to set this flag.
    focused.state.focused = true;
    focused.render_borderless(area, &mut buffer, &local_theme);
    assert_eq!(
        buffer
            .content()
            .iter()
            .find(|cell| cell.symbol() == "S")
            .unwrap()
            .fg,
        theme.accent_color
    );
}

#[test]
fn every_button_variant_uses_the_global_accent_for_keyboard_hover_and_press() {
    use ui::components::{ButtonFrame, ButtonRegion};
    use ui::{RenderCapabilities, RenderContext};
    let area = Rect::new(0, 0, 16, 3);
    for capability in [RenderCapabilities::default(), RenderCapabilities::ansi()] {
        let theme = RenderContext::from_theme(
            &TundraTheme::default().with_accent_color(Color::Rgb(100, 180, 230)),
            Default::default(),
            capability,
        )
        .compatibility_theme();
        let region = ButtonRegion {
            id: "save".into(),
            area,
            disabled: false,
        };
        // Keep a logical selection while input mode changes; it must not leave
        // a second accent visible during pointer interaction.
        for (keyboard, hover, press, expected) in [
            (true, false, false, theme.accent_color),
            (false, false, false, theme.foreground),
            (false, true, false, theme.accent_color),
            (false, true, true, theme.button_pressed_color()),
        ] {
            let mut frame = ButtonFrame::new(
                hover.then(|| region.clone()),
                press.then(|| region.clone()),
                &theme,
            );
            frame.keyboard_focus_visible = keyboard;
            let mut local = theme.clone().with_accent_color(Color::Red);
            local.buttons = Some(frame);
            for variant in 0..3 {
                let mut button = Button::new("save", "Save");
                button.set_focused(true);
                button.state.selected = true;
                let mut buffer = Buffer::empty(area);
                match variant {
                    0 => button.render(area, &mut buffer, &local),
                    1 => button.render_borderless(area, &mut buffer, &local),
                    _ => button.render_surface(area, &mut buffer, &local),
                }
                if variant != 2 {
                    let label = buffer
                        .content()
                        .iter()
                        .find(|cell| cell.symbol() == "S")
                        .unwrap();
                    if capability == RenderCapabilities::default() {
                        assert_eq!(label.fg, expected);
                    } else {
                        assert_ne!(label.fg, label.bg);
                        assert_eq!(label.modifier.contains(Modifier::UNDERLINED), keyboard);
                    }
                }
                if variant != 1 {
                    let border =
                        if capability == RenderCapabilities::default() && (keyboard || hover) {
                            expected
                        } else {
                            theme.border_color
                        };
                    assert_eq!(buffer[(0, 0)].fg, border);
                }
            }
        }
    }
}
