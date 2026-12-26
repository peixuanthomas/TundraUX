# Shell Home

Home chooses the default shortcuts and keeps Launcher available when shortcuts are removed. It takes saved IDs and the available catalog, then supplies the grid's display order and selection. The first visible shortcut is selected initially. An explicit selection follows its ID through order changes and falls back to the first visible item when removed. Opening sends the target ID to the workspace. Organizing requests a new order without changing the displayed order before a successful save. Removing a shortcut leaves its Launcher entry untouched.

Home defines the initial shortcut list. Launcher reads those defaults directly when no list has been saved. Both components share the same shortcut IDs. The host checks the account and saved version through SessionServices. When a covered desktop appears again, it reads the latest saved shortcuts before the first frame.

Run `cargo test --locked -p shell --lib components::home::` to test these rules without a terminal or Shell process.

[Keyboard help](help.rs) covers opening and organizing shortcuts. The host reads the same bindings to open a shortcut, enter organize mode and move an item.

Organize mode sends the dragged shortcut ID and its neighboring shortcut ID. After the profile accepts the order, selection follows the moved shortcut.

Home supplies its own heading, account summary and organize action label to the shortcut grid. The shortcut defaults declare the initial order and required ID. Launcher can restore them without starting a second Home instance.
