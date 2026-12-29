# browser-runtime

`Browser::start` launches one managed, sandboxed headless Chromium process for a
Browser window. All its tabs share a UX-owned profile in `<profile>/chromium`.
Before launch, the runtime removes Brave's numbered `Default/Sessions/Session_*`
window records so the engine starts with one blank tab. Cookies and other site
data stay in the profile. Shell uses the same `MAX_TABS` limit of 24 as the
engine when reopening saved pages alongside incoming links.
Settings and the running browser both use `clear_site_data` after Chromium stops.
It removes only the private Chromium directory, preserving downloads and bookmarks.
The executable comes from the engine installer. The startup probe uses a fresh
temporary profile, checks the protocol version and runs a script on a blank
page to verify that the sandboxed renderer also starts.

`Browser::open_html` uses the same sandboxed engine and input loop for one
local `.html` or `.htm` file. The runtime and the Default apps page share the
[SDK list of HTML extensions](../sdk/src/associations.rs).
It turns the absolute path into a file URL so
Chromium resolves relative resources from the document directory. Each window
uses a temporary profile, denies downloads and closes extra tabs. The regular
browser address bar and navigation commands still reject file URLs.

The first window uses the probe to read the installed engine's user agent.
The process reuses that result for the same engine path. For interactive
browsing, Chromium keeps its platform and version but uses the desktop
`Chrome/` token in place of `HeadlessChrome/` and reports
`navigator.webdriver` as false. These settings apply at launch so the first
request from a new tab and later YouTube video segments agree.

Chromium starts with the TundraUX display language and time zone.
`Command::SetRegion` updates `Accept-Language`, the languages reported by
`navigator`, the default `Intl` locale and the time zone in every tab without
reloading open pages. New tabs receive these settings before navigation,
including tabs opened by links.

The worker exchanges NUL-delimited Chrome DevTools Protocol messages over two
private pipes. Unix passes descriptors 3 and 4. Windows passes the inherited pipe
handles. The worker opens no debugging socket. `Browser::shutdown` waits for
normal shutdown or process group cleanup before a profile or engine change.
`ClearSiteData` closes the engine, removes only the private Chromium profile
and restarts the engine. Shell manages bookmarks, history and preferences separately.

## Input and views

The SDK supplies the shared tab and download records. The browser app receives only IDs, titles, and URLs for tab navigation. Chromium page contents and image buffers remain local to the web view.

Shell sends `Command` values and reads `Event` values after task notifications.
The command and event queues are bounded. A full command queue reports
`WouldBlock` so the host can retry. New page, image and progress snapshots
replace previous snapshots. `Page.document` changes when a document is replaced.
Fragment navigation and `history.pushState` keep the document and its image.
Text-mode typing, key commands and copying carry the original element ID.
The isolated script checks that this element still owns focus before acting.
Input dispatch completes before a subsequent DOM operation can read the selection
or change the focused field.
Select fields map accessible labels back to submitted option values. Text inputs
with suggestions stay editable. Password fields publish only a mask. Debug output for commands and frames omits
input and pixels. Dialogs keep their initiating origin and tab. A background
dialog waits until that tab becomes active.

On Linux the engine inherits upper-case proxy settings if the lower-case equivalents are absent.
Graphics input delivers key codes for space, letters, digits, Insert and function
keys, and sends composed text separately. After an unmodified Escape reaches the
page, the worker exits any remaining document fullscreen view in the same tab.
Queued clicks run together between frame decodes. A second press and its
release both carry a click count of two. While Chromium handles one mouse
move, the worker keeps the latest position so the page can measure motion.
Top-level HTTP 403 and 429 responses keep their status and any
page the site supplied, including manual verification controls.

Text mode reads Chromium's accessibility tree without a depth cutoff and requests DOM details for
controls. Static text keeps line breaks, expands tabs and filters terminal control characters. An isolated script observes mutations, focus, selection and title.
The text snapshot is limited to 4,096 items, around 512 KiB of text and 256
detailed controls. A protocol message over 12 MiB is discarded. An empty or oversized
tree falls back to a text excerpt. Cross-origin embedded frames, canvas and
custom widgets may need the graphics view.

The host selects the runtime display mode for the current document and terminal. In `ViewMode::Reading`, the same tree supplies headings, paragraph text, link
labels and image descriptions. The traversal skips buttons and form subtrees.
When the terminal supports pictures, the worker reads inline image data or
asks Chromium for an already loaded page resource. It decodes up to 32 distinct
sources per page, with a shared 32 MiB pixel limit. An unsupported or unavailable
picture keeps its description. Changing pages or modes releases these pictures.

Graphics mode samples the newest available Chromium frame up to 30 times
per second at up to 1920 × 1200 pixels. For an inline JPEG viewport the worker
checks the capture dimensions and keeps Chromium's compressed image. Other
viewports receive RGBA pixels. A smaller capture limit changes only the stream
resolution. The page keeps its layout and zoom, and pointer input uses the
dimensions of the frame that was clicked. After 400 ms without a new scaled
frame the worker requests a single full-size still.
The worker polls promptly during a burst or a partial message and backs off
when the page is still.
The host and runtime use the same capped viewport dimensions so a proportional
resize above that limit keeps the last image of a static page. If no image
arrives within 250 ms of setup, a page load, or completed input, the worker
requests one screenshot.
If Chromium rejects the stream while attaching a new page, the worker retries
after the initial screenshot, up to three times. A successful stream needs
no further retries or periodic screenshots.
If Chromium signals a change with a cropped stream image, the worker requests
a full viewport screenshot. It keeps one screenshot request in flight and
suppresses repeated images. Pointer coordinates refer to the delivered frame,
including when zoom changes its resolution. Clicks can refer to a frame replaced
up to 500 ms ago while the terminal catches up. The worker retains IDs and
dimensions so that a switch between a device-pixel screenshot and a CSS-pixel
stream does not displace a click or a drag. Interrupted drags release outside
the viewport to avoid a stray click. A different tab, document, viewport size, zoom, or display mode
invalidates those IDs. `Viewport` switches the display
without navigation and suspends capture and sampling while hidden.

## Transfers

For intercepted document or other responses marked as an attachment or
`application/octet-stream`, Chromium waits at the response headers until
`AcceptDownload` or `CancelDownload`. Browser-generated files such as Blob
downloads can bypass those headers and start in the private staging directory.
Chromium writes GUID filenames. Suggested names omit path components, avoid
Windows device names and retain common extensions when shortened. Shell confirms
the final destination and delivers a finished file before the session ends.
Remaining staging files are removed on session close.

Upload prompts use the requesting frame's HTTP(S) origin. The worker retains
the original control in an isolated context and checks it again on confirmation.
Changing tabs, replacing the control, changing file filters or supplying a
symlink cancels delivery. Each path must be an absolute regular file with
no linked ancestors. The shared explorer filter enforces the requested types.
An empty list cancels the request.

## Tests

`cargo test --locked -p browser-runtime` runs the engine-independent tests.
The startup test uses a temporary directory with sample window records and
site files. It does not launch a browser or require access to the macOS Keychain.
Set `TUNDRA_TEST_CHROMIUM` to the path of a verified executable to also exercise
private startup, recovery, local HTTP pages, controls, transfers, cookies,
tab navigation and graphics. The local HTML test loads a stylesheet, script
and image from relative paths and clicks a button. A local page checks the document request,
page scripts and subsequent requests across language and time zone changes, new tabs
and a site data reset. A local player fixture checks the initial
document, the page script and a segment request in the current tab, a new
tab and a tab opened by a link. A fullscreen fixture changes color after a
double click and again after a mouse movement, then checks Escape and other
keys. These tests use temporary profiles and a local
loopback listener. The fixture handles concurrent connections and reads complete
request headers even when Chromium opens a connection early. One test
deliberately stops its own child process.

```sh
TUNDRA_TEST_CHROMIUM="/absolute/path/to/browser" cargo test --locked -p browser-runtime -- --ignored
```
