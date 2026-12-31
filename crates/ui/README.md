# ui

`ui` converts view models into Ratatui layouts, frames, and control geometry. Shell owns routing, persistence, and the host terminal. Components may hold local interaction state and return actions. Renderers read state without executing file or system operations.

[ScreenContent](src/screens/shell/content.rs) is the renderer interface inside UI. Apps expose typed [SDK pages](../sdk/README.md) and actions. AppHost binds them to controls and content areas, then asks UI to lay out, draw and capture the active surface. The workspace paints the returned frames. A content area can expose a document, web surface or native session to the host for clipping and image reuse. These APIs and their drawing types stay out of App crates.

File rows, grid status, icon limits and installation progress use [SDK](../sdk/README.md) data. The renderer draws them without importing the file, launch, diagnostic or update services. Document previews use the [document engine](../document-engine/README.md) directly for shared text and image data.

[TemplateLayout](src/screens/shell/geometry.rs) belongs to one page model at one window size. It measures each active content area on first use. Icons, text, images, overlay placement, button capture and the loading indicator can borrow the result. The directory renderer asks for file rows only after it knows the visible range.

Create a new layout after a resize or a change of view model. An input arriving between frames can request just the controls needed for the current overlay. The terminal surface uses the window's main rectangle directly. List and player templates keep their own layout with their active SDK page.

The [help renderer](src/screens/help.rs) expands shared sections, resolves key names for the platform and wraps localized rows for the available width. Application and Shell component help use the same SDK declarations. The Home, Launcher and Setup rendering tests load the matching Shell component translations. The editor toolbar and menus use the same document commands as keyboard help. Directory and Launcher templates display the actions supplied by the application. Removing an action leaves its button out of the layout. The editor search field gets its next and previous keys from the document commands. Replacement previews show escaped snippets of up to 100 graphemes per value. The underlying edits keep the full text.

## Native content and media

In page-only mode the web view gives the whole window content area to the document. It uses Chromium frames when terminal images are supported and accessible text and controls otherwise. The tab strip, navigation buttons and footer have no drawing or input targets in this mode.

Native key and snapshot types come from [terminal-types](../terminal-types/README.md). The editor renderer maps LSH syntax categories from visible source lines to text roles before resolving theme colors. Shared input intents carry control actions. The host translates them to domain commands.

The [player template](src/player/mod.rs) handles focus, keyboard and media keys, scrolling, slider previews and release inside a control for the SDK player page. Below 106 content columns the toolbar wraps to two rows and playback controls sit below the queue. At 46×16, four queue rows remain visible. The template has no audio runtime dependency. Rendering, input and automation use the same layout. Changing tracks, editing the queue and refreshing output devices cancel stale gestures. Music and the notification panel use the same timeline and seek calculation.

Command Line keeps the process exit code and restart controls visible. The workspace header displays terminal failures.

Browser and Editor can forward a complete JPEG to a verified iTerm2-compatible terminal outside tmux. Shell places the image in the existing content rectangle. Clipped or covered images use character cells, so the picture stays within its pane. Kitty, Sixel and tmux keep their existing image encoders.

[Browser](src/screens/browser/) uses one layout for tab navigation, text controls, engine and transfer dialogs, the pointer and UI Automation. The first row pairs tab titles with individual close controls. When the address field or status would have fewer than 12 cells, the adjacent actions move to a separate row. New tabs show a centered grid of up to four bookmarks per row in both display modes. New windows follow the effective icon mode. A temporary view choice applies to all tabs in that window. Original view requires terminal image support. The More menu offers the system browser on HTTP(S) pages. Text mode wraps words and grapheme clusters to terminal columns, keeps focus on the same control across resizes, preserves paragraph breaks when copying and masks passwords. Find uses the editor’s grapheme-aware literal search, skips password fields, and highlights matches across soft wraps. The centered More menu links to **Settings → Application settings → Browser**. The General card includes the search engine picker and the **Restore previous tabs** checkbox. The other cards group engine and privacy actions. When the engine is missing, **Download and install** has initial keyboard focus above **Browser settings**. The settings button stays in place while installation progress replaces the download option. Repair options remain in Settings. During checks, the engine card offers cancellation. Rollback appears only with a distinct backup. Web selection lists filter option labels while preserving the original option indices. Original view draws the latest visible frame in the page area through the shared terminal image cache.

The browser template maps the current tab, reading request and terminal image support to the runtime view. [Reading mode](src/screens/browser/reading.rs) centers each wrapped line within the page and limits text to 80 columns. A blank row separates adjacent lines and pictures. Selection and search skip the extra spacing. Pictures use the shared terminal image cache and scroll with their text. When pixel data or terminal graphics are unavailable, the image description takes the same centered position.

Browser displays the SDK transfer records, including the current speed, pending destination or final path. The Logs template uses a numeric severity rank for sorting and the localized level and status marker when drawing. The Browser footer shows page details, editing guidance and loading progress. Music keeps the output device visible during playback failures. The workspace header displays feedback from both apps.

The [web view](src/screens/browser/page.rs) preserves a typed address during startup, focuses a new blank tab and uses live item IDs to restore row focus and scrolling after a text update. An empty address bar shows the blinking text cursor as soon as it gains focus. Its search hint returns when focus moves away.

## Module structure

| Location | Contents |
| --- | --- |
| [`foundation/`](src/foundation/) | `input` represents normalized events; `command` defines shortcut scopes and conflicts; `focus` handles traversal and modal traps; `hit_test` orders pointer targets; `intent` describes the resulting UI action. |
| [`components/`](src/components/) | Reusable controls; see the component groups below. |
| [`player/`](src/player/) | Renders SDK player pages and translates input into player events. |
| [`list_detail/`](src/list_detail/) | Hosts the SDK list and detail template and converts input into SDK events. |
| [`screens/`](src/screens/) | Page-specific view models, layouts, hit targets, and rendering; see the screen groups below. |
| [`theme/`](src/theme/) | Palette tokens, terminal color capabilities, component states, syntax colors, render context, and the shared animation clock |
| [`motion`](src/motion.rs), [`surface_motion`](src/surface_motion.rs) | Timing curves, panel expansion and fixed-layout color transitions |
| [`table_sort`](src/table_sort.rs) | Shared sort state, header geometry and drawing, and cell comparison |
| [`automation`](src/automation.rs) | Captures control trees, bounds, sensitive masks, and visible text from actual rendered frames. |
| [`workspace/`](src/workspace/) | `tree` stores splits. `layout` calculates pane geometry and `resize` handles divider positions and previews. `chrome`, `panel`, `split_menu`, and `taskbar` draw global window controls. `frame` translates and clips AppHost frame data. |
| [`editor_media`](src/editor_media.rs), [`terminal_images`](src/terminal_images.rs) | Detect and prepare graphics and fallbacks; crop, cache, and place images from the child terminal. |
| [`assets/`](src/assets/) | Accesses the shared application icon catalog and setup preview assets. See [asset sources](assets/README.md) for the included icons and timezone map. |
| [`ui_test`](src/ui_test.rs) | Provides the renderer and sample data for the shared controls demo. |
| [`build.rs`](build.rs) | Copies the active checkout's resources to the build output for renderers and previews. |

### Screen modules

| Modules under [`src/screens/`](src/screens/) | UI responsibility |
| --- | --- |
| `shell/`, `context`, `home/`, `auth/` | Shared frame and header, render context, Home catalog, and first-run setup |
| `explorer/`, `launcher`, `launcher/edit` | Browser, save picker, grids and lists, entry editor, and run-settings dialogs |
| `editor/`, `script/`, `command_line` | Document canvas and controls, Vim viewport or installation progress, debugger panes, and terminal area |
| `management`, `management_workspace`, `management_touch`, `auto_admin` | Management lists, details, form/actions layouts and touch affordances, plus approval and interactive task surfaces |
| `settings`, `timezone_map`, `clock/`, `system_status/` | Configuration controls, update and timezone screens, clock forms, and dashboard widgets |
| `logs/`, `diagnostics/`, `notifications/`, `help`, `panic`, `screen_keyboard` | Log browsing, check and repair results, notifications, localized F1 shortcuts, fatal-error display, and virtual keyboard geometry |

Video Player controls read playback and speed limits from the SDK and keep hover, focus and slider previews local.

The dashboard uses SDK process sort keys and converts diagnostic row states to SDK check results for the application summary. The size picker uses the offered widget sizes in order. The same rows drive search, drawing and hit testing.

Settings and dashboard pickers use the same first visible row for drawing and hit testing when the wheel scrolls the selection offscreen. [Settings picker geometry](src/screens/settings/picker.rs) provides the search text area, choices and scrollbar to the renderer, automation and pointer handlers. The Apply button uses the selected option’s availability for drawing, hit testing and automation, even if the option is offscreen. Page keys use the measured list height or the visible height of Settings content.

[Settings → Default apps](src/screens/settings/default_apps.rs) lists one file extension per row. Search matches extensions, apps and commands. Enter edits the current match. In the list, Space starts a batch and toggles individual extensions. Changing the search clears checked items. The layout uses extension IDs for the pointer, keyboard and automation, even when scrolling or resizing. Shell supplies the edit form and saves changes.

Settings shows all switches with a known state as `[x]` for on and `[ ]` for off. The same state controls the checkbox in automation. File Explorer includes **Reopen last folder** in the Startup card.

The package SDK host shares the AutoAdmin layout for both manual approval and target confirmation. Pointer input and scrolling use the dialog's window-local area.

Settings uses the full content height for controls. Cards measure localized labels and values, placing controls below their labels when the pair needs more width. Scrolling and hit testing use those same row heights. The workspace header displays selection hints, unavailable reasons and save results. Settings hints, dialog messages, and F1 help use the bundled [English and Chinese language files](../ascii-assets/README.md#interface-language-resources).

First-run setup has a progress rail for language and time, theme and border, and icons and motion. Completed steps can be reopened from the rail. The wheel scrolls choice lists while preserving the selected value. The time, window, and icon samples reflect the current choices. Image previews use the same native icon rendering as Home. Controls use the same rectangles for drawing, pointer input, and automation, including while the on-screen keyboard is open.

Screens with separate `model.rs`, `layout.rs`, and `render.rs` keep the data, rectangles, and drawing code together. Reuse the layout result wherever pointer targets, focus, or an embedded viewport need to match the display.

The notification panel sits under the header. Its full status and single column of cards share a scrollable area. Dismiss, open-log, clear-all, and close buttons use the same rectangles for drawing, keyboard navigation, mouse input, and automation.

The player template uses the SDK page ID for button, track, output device and slider IDs. Music keeps its existing `music.*` controls. A different player gets its own prefix.

While Music or Video Player is playing or paused, a mini player stays above the scrolling area. It shows the track title, the same timeline as Music, and Previous, Play/Pause, Next and Open player buttons. Tracks without a known duration show elapsed time with seeking disabled.

## Workspace frames

Pages render only the content in `ShellFrameLayout.main` and their own overlays. Shell handles the header, window bar, Toast, and modal dialogs, using the same layout for rendering and clicks.

The first-run setup fills the terminal with a single page. The bottom row holds the screen-keyboard button at the right edge. Expanding the keyboard leaves the wizard and its actions above the keys.

The [first-run guide](src/screens/shell/guide.rs) dims Home while keeping the top bar bright. Its arrows follow the title, status area and visible clock in `ShellFrameLayout`. The Close button shares its position with pointer input and automation.

The title at the left opens the power menu, which includes Tasks. Its list of actions is centered in the dialog. The status text can be left-aligned, centered, or right-aligned. Help, clock and Back follow it. When **Show Back button** is on, the right edge shows Esc and its current action. A dimmed Esc marks a tool with no return step.

Each app window has a complete frame with **Minimize**, **Split**, and **Close** controls. In full color, all three controls brighten their background on hover and brighten it further when pressed. Close keeps a readable red label. The Split menu offers left/right, top/bottom, and full screen, with unavailable actions disabled. Full screen retains only the chosen pane and minimizes the others. Window controls, rendering, automation, and hit testing share the same geometry.

In split layouts, window titles expose click and drag actions. During a drag, the source pane dims and the pane under the pointer gets a high-contrast accent frame. Truecolor terminals also tint the target's background.

[Workspace dividers](src/workspace/resize.rs) use the gaps between pane frames for pointer input, hover and automation. The outline preview and committed layout share the same minimum sizes and one-cell snap distance. Grid segments move independently along one axis until they line up again. Split proportions belong to slots and survive a title swap or a temporary reduction in terminal size.

The window bar uses the full bottom row except for the width of the screen-keyboard button when it is visible. Click the title to minimize the focused window, focus another visible pane, or restore a minimized window. The separate × button closes the window. Right-click opens the window menu. Arrows scroll the bar when its titles cannot all fit.

`WorkspaceTree` stores up to three panes in a row or four in a 2×2 grid. A second left/right split divides the whole row evenly, inserting the new pane to the right of the source. A perpendicular split preserves the untouched pane in a T layout. A resize keeps the focused pane visible and restores hidden panes when space returns.

The default minimum is 46×16 content cells per pane. Including frames, one-cell gaps and global bars, 108×20 fits a pair side by side, 146×20 fits three columns, and 108×39 fits two rows or a 2×2 grid. At 146×48 each pane occupies 48×46 cells with 46×44 for the app.

In a 46-column pane, Explorer gives the search input its own row. Editor separates its menus from the filename and wraps status actions. The in-app keyboard can place Ctrl and Alt above the space bar to keep Paste and Hide accessible.

All live windows contribute to the minimum content size, including those in the background. If the workspace cannot fit, the focused window keeps its controls and shows a resize notice. The advanced window panel opens with Ctrl+W then W and can close or force-kill windows while the workspace is too small. F1 help lists the keyboard controls, including Ctrl+Q to close the focused window.

App-host frames carry content in pane-local coordinates. Composition translates and clips cells, controls, and sensitive areas together. Only the focused pane keeps the existing automation IDs. The composed snapshot masks sensitive text in every visible pane. AppHost attaches frame sequence numbers, input tracing serials, confirmed input fences, and first-frame startup timings after UI capture.

AppHosts without terminal image support load complete ASCII catalogs and fonts while omitting unused PNG bytes. Hosts with image support retain the full asset set, including when their current appearance uses ASCII icons.

Shell can compose a retained app frame at a new pane size, clipping from the top left and filling newly exposed space with the canvas color. Images keep the same clipping. Retained controls are non-actionable and the old cursor is hidden. Initial window startup uses a blank canvas for 100ms before showing the localized busy indicator; reduced motion keeps that indicator static.

First-run setup displays which settings are fixed by launch options. Settings rows use their existing disabled state and reason text for those fields.

## Shared controls

| Modules under [`src/components/`](src/components/) | Responsibility |
| --- | --- |
| `foundation`, `surface`, `button`, `tabs`, `nav_rail`, `page_action_bar` | Common geometry and visual state, background surfaces, buttons, navigation, and adaptive action rows |
| `dialog`, `form_dialog`, `context_menu`, `picker`, `text_input` | Shared modal layout, form events, menus, value selection, and text editing or masking |
| `data_table`, `list`, `selection_list`, `command_palette`, `sidebar_workspace`, `scrollbar`, `grid_reorder` | Table/list layout and selection, searchable options, sidebar composition, scrolling, and grid insertion |
| `metric_card`, `progress_gauge`, `update_activity`, `command_status`, `toast` | Present metrics, execution or download progress, command results, and transient feedback |
| `empty_state`, `skeleton`, `busy_indicator`, `rainbow_text`, `roll_text`, `big_text` | Empty/loading states, motion and color affordances, and larger text for supported terminals |

`ProgressGauge` paints the fill and track with terminal cell backgrounds. The fill rounds to the nearest column, and the centered label uses contrast colors for the background beneath each character.

### Forms

`DialogLayout` gives shared and page-specific dialogs the same padded header, top-right close action, body, and raised footer. Its geometry also drives hit testing and automation. Shell dims covered content; only the topmost dialog receives input. Selection lists keep a fixed marker column and a full-row background, while supporting text stays muted.

Password fields use the same mask for measuring the dialog, positioning the cursor and drawing. Submission preserves the original value.

`components::FormDialog` handles form-dialog layout, input, options, switches, scrolling, and buttons in one place. Management, Launcher, Settings and SDK dialogs share its layout, rendering and pointer handling. The caller supplies fields and buttons and the component returns a submit, cancel, or custom action. The caller performs application checks and saving.

```rust
let mut form = FormDialog::new("create", title, vec![
    FormField::text("name", name_label, ""),
    FormField::toggle("keep", keep_label, false),
]);
form.buttons = vec![
    FormButton::new("save", save_label, FormAction::Submit),
    FormButton::new("cancel", cancel_label, FormAction::Cancel),
];
let event = form.handle_event(input, area);
form.render_frame(frame, area, context);
```

Enter moves to the next field and submits from the last field; Space or a tap toggles a switch; Ctrl+Enter submits directly; F10 activates the default submit button. When rebuilding a form, use `interaction_state()` and `with_interaction()` to preserve scroll and drag positions. `ManagementForm` is a compatibility name.

Choice dialogs can display translated labels while returning the original option index and retaining the original field value. Keyboard and pointer confirmation share the same availability check. Form scrollbars use the same measured range for scrolling and dragging.
Disabled permission cells and buttons keep their disabled appearance and expose the same availability in automation.

### Lists and page layouts

The list controller returns `tundra_sdk::list::Event`. Only the service bound to the window can send a reply. The same controller handles local rows, package inventory and lists with their own request types.

SDK list pages pass the host's content area to [`ListDetailController`](src/list_detail/mod.rs). At 92 columns after the sidebar, the template puts the record list and details side by side. At smaller widths, it shows the current record and summary beneath the list. Open Details or F4 opens a full detail view and Back restores the previous focus and list position.

Keyboard, mouse, touch, and automation use the template's shared geometry. The controller indexes records by ID and prepares only the rows in view when it draws. Sorting and refresh retain record identity, including the range selection anchor. The page's command definitions supply the action bar, More menu, shortcuts, and F1 help. Search and selection dialogs preserve the application IDs, and covered controls stay unavailable to input and automation. Opening details by button or F4 restores the previous focus on return. This includes a button reached by Tab. AppHost automation exposes the detail document's focus and scrolling controls. The host can schedule loading redraws through `redraw_interval`.
The table highlights and reports the same selection as the page. In a batch, the focused row can be unchecked even when the batch is empty. Changing a selected record or batch also cancels pending action presses, including changes delivered between pointer down and release.

Management tables size columns by their declared meaning and measure translated headings and cells. The Rich table template converts drag positions to column widths. Dragging and rendering share the same limit of 1 to 120 cells.

The Settings history uses its visible graph rows for arrow keys, page steps, scrolling and pointer targets. Connector rows are drawn as part of the graph. Commit controls and selection are tied to their SHA across resizes.

Directory and picker views use the same [file list interaction](src/screens/explorer/interaction.rs). It tracks focus and the range anchor by native path, measures page steps against the visible rows and keeps scroll and pending pointer captures local to the view. If a resize hides the focused control, the layout returns focus to the file rows when they are visible. Quick Access uses the measured row for drawing, hit testing and release capture. A drag completes only while its directory projection remains current.

The dashboard's [input handling](src/screens/system_status/interaction.rs) uses its measured profile for direction keys, Tab, drag and scroll. A card drag previews the same SDK placement rules used for the saved profile. Releasing outside the canvas or changing the layout discards the preview. The detail table pages through its visible rows. Rendering and pointer capture use the same scrollbar.

Clock uses the shared list viewport for both alarm and timer rows. Its layout maps arrows, paging and pointer hits to the IDs of the displayed entries.

`SelectionList` and `SelectionListItem` reuse the command palette with configurable titles, placeholders, grouped rows, and stable option IDs. `selection_matches` and `selection_search_areas` provide the common filtering and header geometry for specialized Settings, form-choice, and dashboard pickers. Search opens focused above the list; disabled and empty results cannot activate hidden values. The color scheme list shows only names. Appearance displays the active border, accent, and background hex codes in read-only rows. The timezone picker includes a map. Action menus do not add search.

- `DataTable` provides a separate header band, full-row selection and pointer feedback, sorting, and column-width calculation.
- `ListViewport` maps measured rows to record indices and reveals a focused row on request. `ListNavigation` uses the measured page size and can skip rows the caller marks as unavailable. `ListPointerSelection` classifies single selection, toggles and ranges while preserving each view's modifier handling. `ListRangeAnchor` resolves a Shift-click range by record ID in both SDK list details and management tables.
- `DetailPane` restores the launching control after a full detail view closes. The scrollbar uses the visible row count for paging, shared by list details, management tables and logs.
- `SidebarWorkspaceLayout` provides a padded navigation surface, list, and detail columns, switching to top navigation and a vertical layout in narrow windows.
- The [shortcut mapper](src/components/shortcuts.rs) resolves the SDK keys displayed in help. [TableSort](src/table_sort.rs) cycles columns, compares cells and keeps a selected record with its row.
- Packages, management tables and Logs use the same row viewport for rendering and hit testing, and the same column ordering rules with their own sort values. Logs places details beneath the list in narrow panes. Source availability notices use the full list and detail area.
- When log data changes, the UI restores the selected and first visible event IDs while following is paused, or scrolls to the newest records when following.
- `ManagementWorkspace` organizes search, details, action bars, and expert areas that stay expanded when the selected object changes. It measures the editable search area alongside the prefix and toolbar controls.
- A successful package installation can show an Add to Launcher button beside Close in the AutoAdmin result. The dialog uses the same button areas for rendering and pointer input.
- The management details scrollbar uses the wrapped line count for both the scroll range and offset clamping.
- `PageActionBar` supports primary and danger colors, disabled states, and wrapping at the full button-text width in narrow windows, without fixed button-count or three-row limits. Log expert tools reuse the same layout without covering the list. Logs and System Status use the header for feedback. Diagnostics keeps repair progress alongside its actions.
- Home and Launcher show a one-cell ASCII `#` beside draggable names in organize mode. The entire tile accepts the drag. Both pages share the insertion line and its geometry, including row gaps, empty tail slots, and scrollbar exclusion.
- `ManagementViewModel::selected_rows` represents all selected rows; `selected` represents the current position.
- Shared scrollbars draw a thin, muted track and a brighter thumb. The vertical thumb uses half a character cell's width, and the horizontal thumb uses a quarter of its height. `ScrollbarOrientation::hit_test` extends the pointer target by one cell on either side of a vertical bar or above and below a horizontal bar.

Selection dialogs keep this extended scrollbar hit area clear of option rows and the Close button, including the last row of long paths.

The split picker shows a scrollbar when the result rows overflow. Wheel, track and thumb input scroll the rows. Keyboard navigation keeps the selected row in view.

Inside app windows, pages use headings, backgrounds, and whitespace to separate content. Navigation entries and table rows use one line. Shared spacing is one row between groups, two columns between groups, and one cell between grid items; full rows remain clickable. A modal, menu, or input may retain one boundary.

### Grids and wizards

Home and Launcher use the shared [grid measurement](src/components/grid.rs) for rows, columns, scrolling, hit targets and drop positions. Home uses compact variable-height tiles. Launcher keeps fixed-height icons and a one-column details view. The drop indicator follows its entry ID and releasing on a replacement entry cancels the move.

Grid renderers use the App-provided headings, search prefix, action labels and edit prompts. A standalone Home model shows its supplied account name until a grid supplies the localized summary. The Launcher search field receives pointer input in the same measured editable area used to render it.

The Launcher grid and details table resolve the selected ID through the SDK and use the icon area from their layout. The icon editor fits existing text to its canvas without splitting a wide glyph or a combining sequence. A workspace icon records visible pixels and a cell fallback. The parent terminal owns the graphics protocol.

The [wizard layout](src/screens/auth/layout.rs) measures each declared field and action. It places short options on one row, stacks wide labels, and scrolls lists and longer pages. The resulting controls identify their step and drive drawing, hit testing and automation using the same rectangles. Keyboard focus belongs to the current field ID. The layout follows selected values while wheel browsing leaves the draft intact.

### Editors and clock forms

The [search bar](src/screens/editor/search.rs) uses document labels for its options. Its input fields share prefix measurements with rendering. Keys and measured pointer targets produce the same search actions.

[Document cursor input](src/screens/editor/cursor.rs) reads the shared preferences, tracks held arrows and distinguishes reported key repeats from rapid presses on legacy terminals. The editor layout captures the current log position before a reload and restores it against the new viewport, even after a resize.

The configuration menu reads Editor’s localized action labels through the document template, matching the keyboard menu and review forms. Cursor settings use `FormDialog` to lay out, draw and handle the fields, actions and key bindings supplied by the App.

Editor keeps the document title visible during operation feedback. While a read-only rich text preview is being prepared, the shared `BusyIndicator` and a localized label appear in the center of the canvas. Only a visible loading row requests animation frames. Loading and saving progress, search matches and input validation stay with the document. Video keeps the last available frame and retry control on playback failure. The script status line shows the execution state, location and exit code. Debugger lists use the same measured rows for paging, scrolling, drawing and pointer targets. The expression prompt shares its measured text area and enabled state between painting and pointer input.

The [time form](src/screens/clock/input.rs) applies the limits supplied by the clock page to typed digits and wrapping adjustments. It uses the same measured buttons for touch and mouse.

### Page controls

- Home and Launcher tiles show the icon and application name. Keyboard focus underlines the name. Home centers its title, account, and grid within 112 columns and uses name-only tiles when the artwork would force scrolling. Launcher keeps its item count and the selected custom entry's path in the action bar. Explorer keeps selection counts and task progress there. Both use the workspace header for operation feedback.
- Explorer uses the shared form for archive format, output path, and masked password entry. Archive creation and extraction report progress through its file operation controls.
- Explorer puts Back, Parent, and Forward beside the path and fits ten short actions on one row at 108×20, from Open on the left to More on the right. The Delete button retains its trash icon and red feedback through hover and press on truecolor and ANSI terminals. The search row includes a keyboard- and pointer-accessible Include subfolders toggle. Recursive results show paths relative to the search directory. The sidebar and file list each take one Tab stop. Save pickers add filename, Save and Cancel to the same focus order.
- The ordinary editor keeps Save, Undo, and Find visible. Its footer shows the cursor position and filename on the buttons that act on them. Its context menu stays inside the window and preserves the selection. Rich Markdown keeps its selection-formatting menu.
- [Video Player](src/screens/video.rs) fits each frame to the terminal cell aspect ratio. The title, queue navigation, timeline, volume and playback controls share their coordinates with input and automation. Music and video use the same sliders. Changing between Play, Pause and Replay keeps the click target in place.

- PDF previews show the page count and zoom level alongside controls to jump to a page, rotate, zoom or turn the page. Native graphics and color blocks use the same visible region of each prepared page. Large Kitty images use compressed transfer when the payload shrinks.
- The Markdown reader and Office previews wrap long table values and show prepared pictures in reading order. Inline formulas reserve space with the surrounding text, including in table cells. Display formulas and Mermaid diagrams have their own rows. Text remains available for selection and when graphics are unavailable. Headings use native text scaling, rasterized text or ordinary styled text according to terminal support. For large documents, a row index locates the visible blocks and table rows.
- Opening an image uses the read-only canvas, fits its aspect ratio to the terminal cells and blends transparency with the canvas color. The zoom controls start from the center of the image. Text terminals sample the thumbnail at the default size and draw the visible part of the prepared image pixels at higher zoom levels.
- Tall standalone pictures fit the canvas width and scroll vertically. Both native graphics and character blocks draw the visible part of the prepared strips.
- Launcher opens with its search field focused. The field uses `TextInput` and shares its region between rendering and hit testing. The entry menu offers Open, New session for managed apps, Move, and Add to Home. User-added entries also expose Delete and editing actions. Right-click the blank area for launcher-wide actions.
- **Draw text icon** opens a borderless 5 × 2 field. The cursor highlights a cell without moving the drawing. Home and Launcher center the same two rows above the name.
- In image mode, **Set ICO icon** accepts a file path. The icon scales up or down to fit the tile or single details row, preserving its proportions using the terminal's cell dimensions.
- Tab and Shift+Tab move directly between the Settings categories and their controls. Arrows switch categories when that region is focused and operate content otherwise; ordinary numeric options open the shared input dialog.
- Command Line uses searchable pickers for its own shell and the third-party app shell. The latter starts on **Follow Command Line**.
- Classic colors use black surfaces, white text and window borders, green selection and focus, and red close and destructive actions. Disabled controls are gray. The active window has a green title. Terminals limited to classic colors use this palette automatically.
- The Reset category has separate buttons for restoring preferences and clearing all user data. Each button describes its scope and opens a confirmation with Cancel selected.
- The Release update page adds a large action, download meter, and update notes when an update is available. Source updates use a scrollable Git tree with full-row commit targets and a live output panel that moves below the graph in narrow windows.
- The shared terminal minimum is 108×20, with all Home entries and the Command Line available at that size. First-time setup keeps completion with default appearance at the bottom of the visible area while its body scrolls. Home shows the system username as read-only text.

### Input and themes

`TextInput` provides a cursor, selection, scrolling, and password masking. Button hover, pressed, focused, current-item, and disabled styles are calculated centrally by `TundraTheme` and `RenderContext`. See [UI requirements](../../docs/UI-requirements.md) for keyboard, mouse, and touchscreen rules.

A dialog or menu can pass the pointer position to the buttons and list rows it draws. Hover follows the current bounds and leaves the keyboard selection in place. Explorer and Logs use the full list size for scrolling and draw the visible rows. The Logs template groups the selected event’s IDs, translated phase, error chain, paths and retry counts. The detail panel stays on that event when it scrolls out of view.

Text fields and forms use the host's scoped `TextClipboard` for Ctrl+C, Ctrl+X, and Ctrl+V. Cut waits for a successful write. Password fields accept paste and keep their contents out of copy and cut.

The default Tundra palette uses `#071116` for canvas, `#0D1B22` for surfaces, `#13262F` for raised surfaces, `#E6F1F4` for text, `#8EA7B0` for muted text, `#63D3E5` for accent, and `#29434E` for borders. Ordinary buttons have a visible control surface and plain labels. Primary actions use accent fill, while danger actions retain semantic color. Current-item and multi-selection backgrounds remain independent of keyboard focus. Full color also offers 20 built-in schemes. Each sets the canvas, page surfaces, text, borders and accent. Adjacent buttons share the separator, including a half-cell of each fill when their backgrounds differ.

Compatibility themes retain resolved surface colors and the frame's terminal color capability, so page renderers use the same layered palette and ANSI output remains free of RGB colors. `Surface`, `Button`, and `List` accept an explicit background when embedded in a sidebar, dialog, or action band.

## Animations

Shared animations include:

- `ease_in_out_cruise` and `MotionPhases`: three phase durations and a continuous velocity curve.
- Pages, dialogs, and menus keep their final layout and readable body from the first frame, using short color transitions.
- `PanelMotion`, `expand_trailing_pane`: clipped details and on-screen keyboard expansion, with a single expansion value for drawing and hit testing, including during reversal.
- During minimization and restore, the window frame moves between its pane and its title in the scrolled window bar. The preview clips the last displayed text to fit, masks sensitive content in snapshots, and keeps the moving controls out of hit testing. Native images resume when the window settles.
- Active UI transitions and rainbow effects target 144 FPS. Weather retains its 30 FPS cadence.
- [`RollText`](src/components/roll_text.rs) starts each printable ASCII position at a random character and advances it every 20 ms until it matches. Keep one instance and draw `frame(elapsed)` until `duration()`. A line containing non-ASCII text is ready immediately. The `color` field applies to every frame and the final line. It starts with the default theme accent. Set it to the active theme's accent or a chosen foreground when rendering in another theme.
- `RainbowText`: continuous rainbow text colored by terminal character width. `into_text()` exposes each styled grapheme for inline terminal output. Use `TerminalColors::nearest_ansi` to match the terminal palette in classic mode.
- `BusyIndicator`: An eight-frame rotating dot and a 1200ms text sweep with a cosine brightness profile. Wide and combining characters are colored by grapheme and terminal column.

`ui::animate` exports `Tween`, `Spring`, `Clock`, and macros from animate 0.8, with support for Ratatui types such as `Rect`, `Color`, and `Style`:

```rust
use ui::animate::{self, Clock};
```

The compositor owns page and overlay effects. Widgets such as `Toast` track their own progress against the same `MotionFrame`. Keyboard and pointer actions share transitions and take effect immediately. New navigation, reversal, or resize interrupts active motion; reduced motion goes directly to the target. Idle UI has no animation timer, and slow output skips missed frames instead of catching up.

Defaults are 160ms for pages, 180ms for dialogs and details, and 120ms for menus. The keyboard expands over 160ms. Progress graphics interpolate for 200ms without overshoot while numeric values update immediately. Busy indicators occupy one character with an 80ms step; visible truecolor loading labels refresh at 20Hz for the sweep. ANSI keeps the spinner without RGB interpolation. Animation speed applies to both, and reduced motion uses a static ellipsis with no animation timer.

Advanced animation settings reuse `FormDialog` for nine numeric fields in three columns, Tab navigation, range checks, and small-window scrolling. Reset changes the draft; Save validates and commits all values together, while Cancel leaves configuration unchanged. Reset, Save, and Cancel remain visible.

Default acceleration/constant-speed/deceleration phases are page `[40, 80, 40]`, dialog `[45, 90, 45]`, and menu `[30, 60, 30]` milliseconds. Explicit saved timing values and speed settings remain effective.

## Child terminals and images

`TerminalImageFragment` describes RGBA data, source cropping, content-area coordinates, pixel margins, and layers. An app host captures visible placements alongside its rasterized cells. In each pane, placements of the same asset with compatible crops, sizes and backend settings share an encoding. For icons, Kitty can display multiple placements from one upload, while Sixel and iTerm2 reuse the encoded bytes at each new location.

Browser frames, videos and PDF previews sample the original pixels directly for the cell fallback. This avoids a full-size intermediate canvas while keeping the original resolution for the terminal protocol. Cropped, padded and translucent images still use the compositing path. Kitty checks the first 32 KiB before compressing a large image. When compression saves little, opaque images use 24-bit RGB and translucent images keep all four channels.

See the [multi-image measurements](../../docs/performance-terminal-images.md) for reproducible cold, scroll, and adjacent-text workloads.

The editor fits each rich-text graphic to the terminal once for its display size. Office pictures, Markdown images, formulas, diagrams and rasterized headings share this path. Scrolling and selection change which rows are visible. Kitty reuses the uploaded image, while iTerm2 and Sixel reuse encoded rows. Recently used graphics stay in a bounded cache for scrolling back. Zoom and larger windows can use the original pixels.

Newly visible rich-text graphics show their cell fallback while a worker prepares native output. For PDF pages, zoomed pictures, videos and live web pages, the pane retains the most recent complete native image while the next crop or frame is being prepared. A change of document, backend or incompatible placement drops that image. The cache counts encoded bytes and sends Kitty uploads separately from their visible placements.

For a single rectangular preview outside tmux, the host can place the entire image in one Kitty command. This avoids an empty screen when the terminal snapshots an update before it has resolved a large grid of Unicode placeholders. Shared images, scrolling rows and tmux keep their independent Unicode placements.

Sixel and iTerm2 can update an opaque preview over the previous frame at the same location. The encoder keeps the original erase commands on first display, after a move or resize, and for images with transparency. This keeps the old frame on screen during a large transfer without leaving stale text or pixels around the new image.

Home and Launcher tiles resolve the same themed ASCII artwork and image by built-in application ID. Image layout uses the terminal's measured cell size. iTerm2 packets specify the target in terminal cells so images fill the assigned area when a font measurement differs from the terminal's actual cell size. WezTerm on Windows displays each image after the cursor used to place it is hidden. App hosts send icon pixels and pane-local placement to Shell, with half-block cells for frames where an overlay covers the pane. Transparent pixels blend with the tile's current background before both representations are generated.

When a button changes color on hover or press, Shell keeps the last native image for that icon in the same position until the new pixels are ready. Moving the pointer away discards an obsolete hover color. A different icon in the same position starts with its own cell drawing.

`WorkspaceIconCapture::finish(&frame)` checks the completed workspace frame so that later text, wide characters and other icons keep their visible cells. Text terminals, dialog occlusion and layout transitions use character-block compositing. Within child terminals, intersecting image layers, transparent pixels and padded images use character blocks while independent opaque images can use native graphics. Snapshots preserve wide characters, italics, and native cursor shapes; the editor's Vim region shares rendering, PTY sizing, and mouse coordinates through `editor_vim_terminal_area`.

Markdown preview graphics use the same pane-local placements as standalone images. The editor lays out prepared pixels alongside a readable cell fallback, crops placements when the viewport scrolls, and leaves selected text uncovered. App hosts send native heading text, level, style, and location as structured data. Shell generates OSC 66 only when the complete heading fits in the visible pane.

Vim reserves one row for its editor-mode switch and gives the rest to the native terminal. Command Line uses the entire main region. Script output reuses Command Line terminal geometry, reserving a scrollbar column only when history is present.

Command Line and script output reuse the same selection highlight and context menu. Selection uses terminal cell positions and includes a complete wide grapheme when either of its cells is selected.

## Automation snapshots

When external control is enabled, `automation::FrameCapture` collects the control tree during actual rendering:

1. Shell starts the frame with `begin` and marks pages and overlays with `set_group`.
2. Controls record their IDs, names, regions, focus, selection, disabled status, and sensitive status using the actual layout.
3. AppHosts capture the control hierarchy and sensitive rectangles with their pane cells. Shell reads the visible text once from the final composed buffer when it exports the snapshot.

Child terminals that send control declarations add nodes beneath their existing terminal node. Their zero-based PTY rectangles use the same viewport as drawing and pointer input, including scrollbars, status rows, Vim's mode switch, and Script pane offsets. Worker terminals qualify child IDs with their session ID so identical declarations in two panes remain distinct across focus switches. Terminal text without declarations is still available as before.

Only fully visible, enabled controls in a live input surface can expose a click, and the PTY must be accepting mouse reports. Scrollback does not show live controls, and blocked or retained frames cannot activate them. Sensitive declarations omit their reported names and mask their cells in exported control text and full-screen text, including across worker composition. This does not change the terminal's displayed cells or clipboard. Capture only describes the screen. All interactions still use Shell's normal input flow.

## Validation

```sh
cargo test --locked -p ui
cargo test --locked -p ui --test automation
cargo test --locked -p ui --test components form_dialog::
cargo test --locked -p ui --test workspace workspace_layout::
tundra-shell debug ui-test
```

The `components`, `input`, `management_workspace`, `motion`, `screens`, and `workspace` targets group related integration tests. Filter by module name to run a particular workflow. Automation, Editor, file permissions, localization, Logs, and Script each have a dedicated target. Shell tests and real-terminal acceptance checks also cover page hit testing and complete workflows.

Related documentation: [Debug previews](../shell/docs/previews.md), [Shell sessions](../shell/docs/session.md), [UI requirements](../../docs/UI-requirements.md).
