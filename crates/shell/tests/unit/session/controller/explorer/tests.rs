#[cfg(unix)]
#[test]
fn quick_location_helpers_preserve_raw_non_utf8_paths() {
    use super::explorer_quick_location_command;
    use crate::{InputKey, KeyInput};
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let raw_path =
        std::path::PathBuf::from("/tmp").join(OsString::from_vec(b"raw-volume-\xff".to_vec()));
    let mut state = file_service::ExplorerState::new("/current", false, crate::explorer_rules());
    state.quick_locations = vec![
        file_service::ExplorerQuickLocation::new("before", "Before", "/before", "folder"),
        file_service::ExplorerQuickLocation::volume("raw", "Raw", raw_path.clone()),
        file_service::ExplorerQuickLocation::new("after", "After", "/after", "folder"),
    ];
    let mut model = ui::ExplorerViewModel::new("/current", Vec::new(), None);
    model.quick_locations = state
        .quick_locations
        .iter()
        .map(|location| {
            let mut view = ui::ExplorerQuickLocationViewModel::new(
                location.id.clone(),
                location.localized_label().render_current(),
                location.path.display().to_string(),
                location.icon_key.clone(),
            );
            view.kind = location.kind;
            view
        })
        .collect();
    model.quick_locations[1].current = true;

    let mut interaction = ui::ExplorerInteraction::default();
    interaction.navigate_location(&KeyInput::new(InputKey::Down), &model);
    assert_eq!(interaction.location_index(&model), Some(2));
    interaction.remember_location(model.quick_locations[1].id.clone());
    interaction.navigate_location(&KeyInput::new(InputKey::Up), &model);
    assert_eq!(interaction.location_index(&model), Some(0));
    assert_eq!(
        explorer_quick_location_command(&model, &state, 1),
        Some(file_service::ExplorerCommand::Navigate(raw_path))
    );
}
