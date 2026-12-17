use std::sync::Arc;
use terminal_types::{
    CommandLineCell, CommandLineTerminalSnapshot, Key, KeyEvent, KeyModifiers,
    TerminalImageFragment,
};

#[test]
fn sparse_cells_and_image_bytes_survive_without_a_drawing_library() {
    let mut snapshot = CommandLineTerminalSnapshot::<[u16; 4]>::blank(4, 2);
    snapshot.set_cell(
        1,
        0,
        CommandLineCell {
            symbol: "界".into(),
            ..Default::default()
        },
    );
    snapshot.set_cell(4, 1, CommandLineCell::default());
    assert_eq!(snapshot.cell(1, 0).unwrap().symbol, "界");
    assert!(snapshot.cell(4, 1).is_none());
    snapshot.cells.truncate(3);
    assert!(snapshot.cell(1, 1).is_none());
    snapshot.images.push(TerminalImageFragment {
        image_id: 7,
        width: 1,
        height: 1,
        rgba: Arc::from([0, 127, 255, 255]),
        source: [0, 0, 1, 1],
        padding: [0; 4],
        cell_size: [8, 16],
        area: [0, 0, 1, 1],
        z_index: 0,
    });
    let next = snapshot.clone();
    assert!(Arc::ptr_eq(&snapshot.images[0].rgba, &next.images[0].rgba));
}

#[test]
fn native_press_repeat_release_keep_the_original_key_and_modifiers() {
    let press = KeyEvent::with_modifiers(Key::F(5), KeyModifiers::shift());
    let repeat = press.clone().repeated();
    let release = press.clone().released();
    assert!(press.is_press_like());
    assert!(repeat.is_press_like());
    assert!(!release.is_press_like());
    assert_eq!(press.stroke(), repeat.stroke());
    assert_eq!(press.stroke(), release.stroke());
}
