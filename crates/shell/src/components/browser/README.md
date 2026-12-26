# Shell Browser

Browser implements the SDK [web template](../../../../sdk/src/web.rs). It routes incoming links to the startup tab or new tabs, stops a load on refresh, interprets addresses and searches, restores tabs, checks tab identifiers, prepares bookmark drafts, checks saved addresses before navigation, updates bookmarks and history, and chooses whether a file selection can satisfy an upload or download. The host supplies the saved library, engine state and available display modes. The component returns navigation requests and tells the host when to save the updated library.

[History rules](view.rs) report completed navigations and late titles once. The web template keeps the address draft and restores focus after a tab change. Browser requests reading mode only for a document. The host decides whether it can include pictures.

Browser starts in original view with image icons and text view with ASCII icons. Changing the view applies to the current window until it closes. The footer has a separate **Reading mode** button. **Exit reading** returns to the previous view. Copy and paste remain available through their keyboard shortcuts.

Standalone HTML windows share the page controls. Their shortcuts and F1 help include refresh, back and forward, leaving tab and address commands out of the window.

The [engine rules](engine.rs) schedule version checks, reuse a running check on first install, and stop cancelled or superseded jobs from restarting. Browser selects notices for version changes and preserves network and renderer error codes in both languages. Shell calls these functions and the download tracker directly. Background workers use the installation service.

[Download tracking](downloads.rs) requests a destination once, samples transfer speeds and ignores late progress after cancellation or failure. For a completed download, [Browser](downloads.rs) supplies a new filename if the destination already exists. The file service keeps the chosen directory and never overwrites an existing file. Only the published path enters the recent downloads list. Browser keeps the newest 100 paths and moves a repeat to the front.

Settings reads `PREFERENCES` without launching Chromium. Both Settings and a running Browser use the same preference update function. When Browser is closed, Shell can check and manage its engine without creating a hidden browser window. Only the provider, tab preference, engine status and errors go to Settings.

Run `cargo test --locked -p shell --lib components::browser::` without a browser engine or terminal.

[Keyboard help](help.rs) covers browser shortcuts and manual verification. Address, tab, history, download and zoom commands declare their keys here. The web engine handles native page input.
