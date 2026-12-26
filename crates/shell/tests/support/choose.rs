use std::fmt::Debug;

// The compact display reverses the controls and uses one line. Both return a
// typed action from the displayed choices, never the index in the App's data.
pub fn choose<K: PartialEq + Debug>(
    compact: bool,
    choices: impl IntoIterator<Item = (K, String, bool)>,
    wanted: K,
) -> K {
    let mut choices: Vec<_> = choices.into_iter().collect();
    if compact {
        choices.reverse();
    }
    let text = choices
        .iter()
        .map(|(_, label, enabled)| {
            assert!(!label.is_empty());
            if *enabled {
                label.clone()
            } else {
                format!("[{label}]")
            }
        })
        .collect::<Vec<_>>()
        .join(if compact { " | " } else { "\n" });
    let index = choices
        .iter()
        .position(|(key, _, enabled)| *enabled && *key == wanted)
        .unwrap_or_else(|| panic!("Missing {wanted:?} in {text}"));
    choices.remove(index).0
}
