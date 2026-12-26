use browser_runtime::{
    Browser, Command, DownloadState, Event, Kind, Page, Pointer, Region, ViewMode,
};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use watchdog::{AppCriticality, AppDescriptor, AppId, WatchdogConfig, WatchdogRuntime};

fn executable() -> PathBuf {
    std::env::var_os("TUNDRA_TEST_CHROMIUM")
        .expect("set TUNDRA_TEST_CHROMIUM to a Chromium executable")
        .into()
}

#[test]
#[ignore = "requires a real sandboxed Chromium browser"]
fn startup_probe() {
    browser_runtime::probe(&executable()).unwrap();
}

const MAIN: &str = r#"<!doctype html><meta charset="utf-8"><title>Test Home</title>
<h1>Hello 你好</h1>
<form onsubmit="event.preventDefault(); statusLine.textContent='Form submitted';">
<label>Query <input name="q"></label>
<label>Secret <input type="password" name="pw"></label>
<button>Submit</button></form>
<label>Check<input type="checkbox"></label>
<label>Colour<select onchange="statusLine.textContent=this.value">
<option value="red">Red</option><option value="blue">Blue</option></select></label>
<button onclick="statusLine.textContent=prompt('Example', 'Default')">Prompt</button>
<input type=file multiple accept=".txt" onchange="statusLine.textContent='Files '+this.files.length">
<p id="statusLine">Ready</p>
<a href="/download">Download</a>
<a href="/next" onclick="document.cookie='test=first'">Next</a>"#;
const NEXT: &str = r#"<!doctype html><meta charset="utf-8"><title>Second</title>
<button style="position:fixed;left:0;top:0;width:200px;height:80px"
onclick="document.title='Clicked'">Click</button>
<input aria-label="Note" style="position:fixed;left:0;top:100px;width:200px;height:50px"
onkeydown="if(event.key=='Enter')document.title=this.value">
<p id="cookie"></p><script>document.querySelector('#cookie').textContent=document.cookie||'Empty';</script>"#;
const READING: &str = r#"<!doctype html><meta charset="utf-8"><title>Story</title>
<h1>冬日</h1><p>Before <a href="/next">the link</a> after.</p>
<button><span>Sign up</span><img src="/photo.gif" alt="Icon"></button>
<form><p>Form help</p><label>Password<input type=password></label><input type=submit value=Send></form>
<a href="/" role="button">Join now</a><button disabled>Unavailable</button>
<img src="/photo.gif" alt="Snow"><a href="/next"><img src="/photo.gif" alt="Lake"></a>
<img src="data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw==" alt="Ice">
<p>Last line</p>"#;
const ANIMATED: &str = r#"<!doctype html><title>Animated</title><body><h1>Motion</h1>
<button style="position:fixed;left:0;top:0;width:200px;height:80px" onclick="document.title='Clicked '+(++count)">Click</button>
<script>let count=0;onkeydown=()=>document.title='Count '+count;
let n=0;setInterval(()=>document.body.style.backgroundColor='hsl('+(++n*8)+' 50% 80%)',25)</script>"#;
const FULLSCREEN: &str = r#"<!doctype html><title>Player</title>
<style>html:fullscreen { background: blue }</style><body>Player<script>
const clicks = [];
onclick = e => clicks.push(e.detail);
ondblclick = e => {
    if (e.detail === 2 && clicks.join() === '1,2') document.documentElement.requestFullscreen();
};
document.onfullscreenchange = () => document.title = document.fullscreenElement ? 'Full' : 'Exited';
onmousemove = e => {
    if (document.fullscreenElement && e.clientX === 215 && e.clientY === 140 && e.movementX === 15)
        document.documentElement.style.background = 'lime';
};
onkeydown = e => document.title = e.key + ' ' + e.code + ' ' + e.keyCode;
</script>"#;
const DYNAMIC: &str = r#"<!doctype html><title>Loading</title><body><script>
setTimeout(() => {
  let root=document.body;
  for(let i=0;i<65;i++) {
    root=root.appendChild(document.createElement('section'));
    root.setAttribute('aria-label','section');
  }
  root.innerHTML='<h1>Timeline ready</h1><button>Read more</button>';
  history.replaceState({}, '', '/feed');
}, 300);
</script>"#;
const GUARDED: &str = r#"<!doctype html><meta charset=utf-8>
<label>Secret<input type=password onclick="other.focus()"></label>
<label>Other<input id=other onkeydown="document.title='Unexpected key'"></label>
<input id=picker type=file accept=".txt" onchange="document.title='Unexpected upload'">
<button onclick="picker.accept='.pdf'; document.title='Changed'">Change filter</button>"#;
const CONTAINER: &str = r#"<!doctype html><body>
<iframe id="child" style="position:fixed;top:0;left:0;border:0"></iframe>
<script>
window.onmessage = event => document.title = event.data;
child.src = 'http://127.0.0.1:' + location.search.slice(1) + '/child';
</script>"#;
const CHILD: &str = r#"<!doctype html>
<input type=file accept=".txt" style="position:fixed;left:0;top:0;width:200px;height:55px"
onchange="parent.postMessage('Delivered','*')">
<button style="position:fixed;left:0;top:60px;width:130px;height:40px"
onclick="parent.postMessage('Button pressed','*')"
onkeydown="parent.postMessage('Key '+event.code,'*')">Continue</button>
<script>parent.postMessage('Frame ready','*')</script>"#;
const DIALOG_OWNER: &str = r#"<!doctype html><h1>Owner</h1>
<script>onstorage = e => {
    if (e.key === 'ask') {
        localStorage.setItem('started','1');
        document.title = prompt('Original tab');
    }
}</script>"#;
const DIALOG_SENDER: &str = r#"<!doctype html><button onclick="localStorage.setItem('ask','1')">Ask</button>
<input aria-label="Foreground">
<script>onstorage = e => { if(e.key==='started') document.title='Started'; }</script>"#;
const PLAYER: &str = r#"<!doctype html><a href="/player" target="_blank">Loading</a><script>
const agent = navigator.userAgent;
const controlled = navigator.webdriver;
fetch('/segment').then(r => r.text()).then(header => {
    document.querySelector('a').textContent = 'Player ' + (controlled ? 'automated' :
        agent.includes('HeadlessChrome/') ? 'headless' :
        agent !== header ? 'inconsistent' : 'ready');
});
</script>"#;

fn serve(listener: TcpListener, stop: &AtomicBool) {
    listener.set_nonblocking(true).unwrap();
    thread::scope(|scope| {
        while !stop.load(Ordering::Relaxed) {
            let Ok((stream, _)) = listener.accept() else {
                thread::sleep(Duration::from_millis(5));
                continue;
            };
            // Chromium can open an idle connection before sending another request.
            scope.spawn(move || respond(stream));
        }
    });
}

fn respond(mut stream: TcpStream) {
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let mut lines = BufReader::new(&stream).take(16 * 1024).lines();
    let Some(Ok(request)) = lines.next() else {
        return;
    };
    let mut agent = String::new();
    let mut language = String::new();
    loop {
        let Some(Ok(line)) = lines.next() else {
            return;
        };
        if line.is_empty() {
            break;
        }
        if let Some((key, value)) = line.split_once(':') {
            if key.eq_ignore_ascii_case("user-agent") {
                agent = value.trim().to_owned();
            } else if key.eq_ignore_ascii_case("accept-language") {
                language = value.trim().split(',').next().unwrap().to_owned();
            }
        }
    }
    let path = request.split_ascii_whitespace().nth(1);
    if path == Some("/photo.gif") {
        let image = base64_simd::STANDARD
            .decode_to_vec(b"R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw==")
            .unwrap();
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: image/gif\r\nContent-Length: {}\r\n\r\n",
            image.len()
        )
        .unwrap();
        stream.write_all(&image).unwrap();
        return;
    }
    let status = match path {
        Some("/limit") => "429 Too Many Requests",
        Some("/denied" | "/empty-denied") => "403 Forbidden",
        _ => "200 OK",
    };
    let language_page;
    let (headers, body) = match path {
        Some("/language") => {
            language_page = format!(
                r#"<!doctype html><a href="/language" target="_blank">Loading</a><script>
const {{locale, timeZone}} = Intl.DateTimeFormat().resolvedOptions();
const languages = [navigator.language, navigator.languages[0], locale, Intl.NumberFormat().resolvedOptions().locale];
const offset = new Date('2026-01-01T00:00:00Z').getTimezoneOffset();
fetch('/language-header').then(r => r.text()).then(header =>
    document.querySelector('a').textContent =
        ['Language', '{language}', ...languages, header, timeZone, offset].join(' '));
</script>"#
            );
            ("Content-Type: text/html", language_page.as_str())
        }
        Some("/language-header") => ("Content-Type: text/plain", language.as_str()),
        Some("/limit") => ("Content-Type: text/html", "<h1>Check the request</h1>"),
        Some("/denied") => ("Content-Type: text/html", "<h1>Access denied</h1>"),
        Some("/") => ("Content-Type: text/html", MAIN),
        Some("/next") => ("Content-Type: text/html", NEXT),
        Some("/reading") => ("Content-Type: text/html", READING),
        Some("/animated") => ("Content-Type: text/html", ANIMATED),
        Some("/dynamic") => ("Content-Type: text/html", DYNAMIC),
        Some("/guarded") => ("Content-Type: text/html", GUARDED),
        Some(path) if path.starts_with("/container?") => ("Content-Type: text/html", CONTAINER),
        Some("/child") => ("Content-Type: text/html", CHILD),
        Some("/owner") => ("Content-Type: text/html", DIALOG_OWNER),
        Some("/sender") => ("Content-Type: text/html", DIALOG_SENDER),
        Some("/player") if agent.contains("HeadlessChrome/") => {
            ("Content-Type: text/html", "<p>Player headless document</p>")
        }
        Some("/player") => ("Content-Type: text/html", PLAYER),
        Some("/fullscreen") => ("Content-Type: text/html", FULLSCREEN),
        Some("/segment") => ("Content-Type: text/plain", agent.as_str()),
        Some("/static") => (
            "Content-Type: text/html",
            "<title>Host Test</title><h1>Hello</h1><input value=sample><script>onkeydown=()=>history.pushState({},'', '#state')</script>",
        ),
        Some("/download") => (
            "Content-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"result.txt\"",
            "Downloaded file",
        ),
        _ => ("Content-Type: text/plain", ""),
    };
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\n{headers}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
}

#[track_caller]
fn wait(browser: &Browser, condition: impl Fn(&Event) -> bool) -> Event {
    let limit = Instant::now() + Duration::from_secs(10);
    while Instant::now() < limit {
        if let Some(event) = browser.try_recv() {
            assert!(!matches!(&event, Event::Closed));
            assert!(!format!("{event:?}").contains("private-123"));
            if condition(&event) {
                return event;
            }
            if let Event::Error(code) = &event {
                panic!("browser error {code}");
            }
        } else {
            thread::sleep(Duration::from_millis(10));
        }
    }
    panic!("browser did not reach the expected state");
}

#[track_caller]
fn page(browser: &Browser, condition: impl Fn(&Page) -> bool) -> Page {
    let Event::Page(page) = wait(
        browser,
        |event| matches!(event,Event::Page(p) if condition(p)),
    ) else {
        unreachable!()
    };
    page
}

fn has(page: &Page, text: &str) -> bool {
    page.items.iter().any(|i| i.text.contains(text))
}

struct Stop<'a>(&'a AtomicBool);

impl Drop for Stop<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed)
    }
}

#[test]
#[ignore = "requires local loopback"]
fn server_handles_preconnect_and_fragmented_headers() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let done = AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(|| serve(listener, &done));
        let _stop = Stop(&done);
        let mut first = TcpStream::connect(addr).unwrap();
        first.write_all(b"GET /ani").unwrap();
        let mut second = TcpStream::connect(addr).unwrap();
        second
            .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .unwrap();
        let mut body = String::new();
        second.read_to_string(&mut body).unwrap();
        assert!(body.ends_with(MAIN));
        first
            .write_all(b"mated HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .unwrap();
        body.clear();
        first.read_to_string(&mut body).unwrap();
        assert!(body.ends_with(ANIMATED));
    });
}

fn with_watchdog(run: impl FnOnce(&watchdog::AppWatchdog, &std::path::Path)) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let config = WatchdogConfig::new(
        root.join("logs"),
        root.join("fallback"),
        root.join("data"),
        "browser-test",
        "1",
    );
    let (runtime, process) = WatchdogRuntime::start_isolated(config).unwrap();
    let watchdog = process
        .register_app(AppDescriptor::new(
            AppId::from_static("browser"),
            "Browser",
            "1",
            AppCriticality::Optional,
        ))
        .unwrap();
    run(&watchdog, &root);
    runtime.shutdown().unwrap();
}

fn with_browser(run: impl FnOnce(&Browser, &str, &std::path::Path)) {
    with_watchdog(|watchdog, root| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let done = AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| serve(listener, &done));
            let _stop = Stop(&done);
            let browser = Browser::start(
                watchdog,
                executable(),
                root.join("profile"),
                root.join("downloads"),
                Region::new("en-US", "UTC"),
            )
            .unwrap();
            run(&browser, &url, root);
            browser.shutdown();
            assert_eq!(
                std::fs::read_dir(root.join("downloads")).unwrap().count(),
                0
            );
        });
    });
}

#[test]
fn local_html_rejects_non_documents_before_starting_chromium() {
    with_watchdog(|watchdog, root| {
        let open =
            |path| Browser::open_html(watchdog, PathBuf::new(), path, Region::new("en-US", "UTC"));
        for path in [PathBuf::from("relative.html"), root.join("private.txt")] {
            assert!(matches!(open(path), Err(e) if e.kind() == std::io::ErrorKind::InvalidInput));
        }
        let directory = root.join("folder.html");
        std::fs::create_dir(&directory).unwrap();
        for path in [directory, root.join("missing.html")] {
            let browser = open(path).unwrap();
            wait(
                &browser,
                |e| matches!(e, Event::Error(code) if code == "FILE_MISSING"),
            );
            browser.shutdown();
        }
    });
}

#[test]
#[ignore = "requires a real sandboxed Chromium browser"]
fn local_html_loads_relative_resources_and_accepts_input() {
    with_watchdog(|watchdog, root| {
        let path = root.join("网页 #100%.HTM");
        std::fs::write(
            &path,
            r#"<!doctype html><meta charset="utf-8">
            <link rel="stylesheet" href="style.css">
            <img src="icon.svg" alt="Icon">
            <button onclick="this.textContent='Clicked'">Loading</button>
            <script src="page.js"></script>"#,
        )
        .unwrap();
        std::fs::write(root.join("style.css"), "button { color: rgb(1, 2, 3); }").unwrap();
        std::fs::write(
            root.join("icon.svg"),
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="24"/>"#,
        )
        .unwrap();
        std::fs::write(
            root.join("page.js"),
            r#"
            window.onload = () => {
                const b = document.querySelector('button');
                if (getComputedStyle(b).color === 'rgb(1, 2, 3)' && document.images[0].naturalWidth === 32)
                    b.textContent = '已加载';
            };
        "#,
        )
        .unwrap();
        let browser =
            Browser::open_html(watchdog, executable(), path, Region::new("zh-CN", "UTC")).unwrap();
        let viewport = |mode| Command::Viewport {
            jpeg_height: None,
            width: 800,
            height: 480,
            mode,
            visible: true,
        };
        browser.send(viewport(ViewMode::Text)).unwrap();
        let loaded = page(&browser, |p| has(p, "已加载"));
        let button = loaded
            .items
            .iter()
            .find(|i| i.kind == Kind::Button)
            .unwrap();
        browser.send(Command::Activate(button.id)).unwrap();
        page(&browser, |p| has(p, "Clicked"));
        browser.send(viewport(ViewMode::Graphics)).unwrap();
        wait(
            &browser,
            |e| matches!(e, Event::Frame(f) if f.width == 800 && f.height == 480),
        );
        browser.shutdown();
    });
}

#[test]
#[ignore = "requires a real Chromium executable and local loopback"]
fn reading_mode_preserves_article_text_and_loaded_images() {
    with_browser(|browser, url, _| {
        let switch = |mode| {
            browser
                .send(Command::Viewport {
                    width: 940,
                    height: 500,
                    visible: true,
                    mode,
                    jpeg_height: None,
                })
                .unwrap()
        };
        browser
            .send(Command::Navigate(format!("{url}reading")))
            .unwrap();
        let original = page(browser, |p| has(p, "Sign up"));
        switch(ViewMode::Reading { images: true });
        let story = page(browser, |p| p.images.len() == 2);
        assert_eq!(story.document, original.document);
        assert_eq!(
            story
                .items
                .iter()
                .filter(|i| !i.text.trim().is_empty())
                .map(|i| i.text.as_str())
                .collect::<Vec<_>>(),
            [
                "冬日",
                "Before the link after.",
                "Snow",
                "Lake",
                "Ice",
                "Last line"
            ]
        );
        assert!(story.items.iter().all(|i| !i.interactive()));
        assert!(story.images.values().all(|image| image.rgba.len() == 4));
        switch(ViewMode::Reading { images: false });
        page(browser, |p| {
            p.images.is_empty() && has(p, "Lake") && !has(p, "Sign up")
        });
        switch(ViewMode::Text);
        page(browser, |p| {
            p.document == original.document && has(p, "Sign up")
        });
    });
}

#[test]
#[ignore = "requires a real Chromium executable and local loopback"]
fn page_requests_and_scripts_follow_the_display_language_and_timezone() {
    with_browser(|browser, url, _| {
        let url = format!("{url}language");
        let change = |language, timezone| {
            browser
                .send(Command::SetRegion(Region::new(language, timezone)))
                .unwrap();
        };
        let check = |command, previous, language: &str, timezone: &str, offset: i32| {
            let new_tab = matches!(command, Command::NewTab(_));
            browser.send(command).unwrap();
            let current = page(browser, |p| {
                if new_tab {
                    assert_ne!(p.url, "about:blank");
                }
                p.document != previous && has(p, "Language ")
            });
            let link = current.items.iter().find(|i| i.kind == Kind::Link).unwrap();
            assert_eq!(
                link.text,
                format!("Language {} {timezone} {offset}", [language; 6].join(" "))
            );
            (current.document, link.id)
        };
        let (first, _) = check(Command::Navigate(url.clone()), 0, "en-US", "UTC", 0);
        change("zh-CN", "UTC");
        let (reloaded, _) = check(Command::Reload, first, "zh-CN", "UTC", 0);
        change("zh-CN", "Asia/Tokyo");
        let (updated, _) = check(Command::Reload, reloaded, "zh-CN", "Asia/Tokyo", -540);
        let (second, link) = check(
            Command::NewTab(url.clone()),
            updated,
            "zh-CN",
            "Asia/Tokyo",
            -540,
        );
        change("fr-FR", "Asia/Tokyo");
        check(Command::Activate(link), second, "fr-FR", "Asia/Tokyo", -540);
        browser.send(Command::ClearSiteData).unwrap();
        wait(browser, |e| matches!(e, Event::SiteDataCleared));
        check(Command::Navigate(url), 0, "fr-FR", "Asia/Tokyo", -540);
    });
}

#[test]
#[ignore = "requires a real Chromium executable and local loopback"]
fn player_and_segment_requests_see_the_same_interactive_browser() {
    with_browser(|browser, url, _| {
        let player = format!("{url}player");
        let open = |command, previous| {
            browser.send(command).unwrap();
            let current = page(browser, |p| p.tab != previous && has(p, "Player "));
            assert!(has(&current, "Player ready"), "{:?}", current.items);
            current
        };
        let first = open(Command::Navigate(player.clone()), 0);
        let second = open(Command::NewTab(player), first.tab);
        let link = second.items.iter().find(|i| i.kind == Kind::Link).unwrap();
        open(Command::Activate(link.id), second.tab);
    });
}

#[test]
#[ignore = "requires a real Chromium executable and local loopback"]
fn interactive_page() {
    with_browser(|browser, url, root| {
        let send = |c| browser.send(c).unwrap();
        send(Command::Navigate(url.to_owned()));
        let main = page(browser, |p| has(p, "你好"));
        let item = |kind: &Kind| main.items.iter().find(|v| &v.kind == kind).unwrap().id;
        let named = |label: &str| main.items.iter().find(|v| v.text == label).unwrap().id;
        let query = item(&Kind::Input);
        send(Command::Activate(query));
        send(Command::Input {
            id: query,
            text: "中文输入".into(),
        });
        page(browser, |p| {
            p.focused == Some(query)
                && p.caret == Some(4)
                && p.items.iter().any(|v| v.value == "中文输入")
        });
        for i in 0..12 {
            let expected = if i == 0 {
                "中文输入".to_owned()
            } else {
                format!("中文输入{i}")
            };
            if i > 0 {
                send(Command::Input {
                    id: query,
                    text: expected.clone(),
                });
            }
            send(Command::InputKey {
                id: query,
                key: "a".into(),
                modifiers: 2,
            });
            send(Command::InputCopy(query));
            wait(browser, |e| matches!(e,Event::Copied(s) if s == &expected));
        }

        let password = item(&Kind::Password);
        send(Command::Activate(password));
        send(Command::Input {
            id: password,
            text: "private-123".into(),
        });
        page(browser, |p| {
            p.focused == Some(password) && p.items.iter().any(|v| v.value == "***********")
        });
        send(Command::InputKey {
            id: password,
            key: "a".into(),
            modifiers: 2,
        });
        send(Command::InputCopy(password));
        send(Command::InputKey {
            id: password,
            key: "Enter".into(),
            modifiers: 0,
        });
        page(browser, |p| has(p, "Form submitted"));
        send(Command::Activate(item(&Kind::Checkbox(false))));
        page(browser, |p| {
            p.items.iter().any(|v| v.kind == Kind::Checkbox(true))
        });
        let select = main
            .items
            .iter()
            .find(|it| matches!(&it.kind,Kind::Select(v) if v.len()==2))
            .unwrap();
        assert_eq!(select.value, "red");
        send(Command::SetValue {
            id: select.id,
            value: "blue".into(),
        });
        let changed = page(browser, |p| has(p, "blue"));
        assert_eq!(
            changed
                .items
                .iter()
                .find(|i| i.id == select.id)
                .unwrap()
                .value,
            "blue"
        );
        send(Command::Activate(named("Prompt")));
        let Event::Dialog(dialog) = wait(browser, |e| matches!(e, Event::Dialog(_))) else {
            unreachable!()
        };
        assert_eq!(dialog.message, "Example");
        assert_eq!(dialog.tab, main.tab);
        assert_eq!(dialog.origin, url.trim_end_matches('/'));
        send(Command::Dialog {
            id: dialog.id,
            accept: true,
            text: "Confirmed".into(),
        });
        page(browser, |p| has(p, "Confirmed"));
        send(Command::Find {
            text: "Hello".into(),
            backwards: false,
        });
        wait(browser, |e| matches!(e, Event::Found(true)));
        send(Command::Copy);
        wait(browser, |e| matches!(e,Event::Copied(v) if v=="Hello"));

        send(Command::Activate(item(&Kind::File)));
        let Event::Upload(upload) = wait(browser, |e| matches!(e, Event::Upload(_))) else {
            unreachable!()
        };
        assert!(upload.multiple);
        assert_eq!(upload.origin, url.trim_end_matches('/'));
        assert_eq!(upload.accept, ".txt");
        send(Command::Upload {
            id: upload.id,
            paths: Vec::new(),
        });
        send(Command::Activate(item(&Kind::File)));
        let Event::Upload(second) = wait(browser, |e| matches!(e, Event::Upload(_))) else {
            unreachable!()
        };
        assert_ne!(upload.id, second.id);
        let files = vec![root.join("一.txt"), root.join("two.txt")];
        for f in &files {
            std::fs::write(f, "fixture").unwrap();
        }
        send(Command::Upload {
            id: upload.id,
            paths: files.clone(),
        });
        wait(
            browser,
            |e| matches!(e,Event::Error(v) if v=="STALE_ELEMENT"),
        );
        send(Command::Upload {
            id: second.id,
            paths: files,
        });
        page(browser, |p| has(p, "Files 2"));

        send(Command::Activate(named("Download")));
        let Event::Download(d) = wait(browser, |e| matches!(e, Event::Download(_))) else {
            unreachable!()
        };
        assert_eq!(d.name, "result.txt");
        assert!(matches!(d.state, DownloadState::InProgress));
        assert_eq!(d.total, Some(15));
        for entry in std::fs::read_dir(root.join("downloads")).unwrap() {
            assert_eq!(std::fs::read_dir(entry.unwrap().path()).unwrap().count(), 0);
        }
        send(Command::CancelDownload(d.id.clone()));
        wait(
            browser,
            |e| matches!(e,Event::Download(v) if v.id==d.id && v.state==DownloadState::Cancelled),
        );
        send(Command::Activate(named("Download")));
        let Event::Download(d) = wait(
            browser,
            |e| matches!(e, Event::Download(d) if d.state==DownloadState::InProgress),
        ) else {
            unreachable!()
        };
        send(Command::AcceptDownload(d.id.clone()));
        let Event::Download(completed) = wait(
            browser,
            |e| matches!(e,Event::Download(dl) if matches!(dl.state,DownloadState::Finished(_))),
        ) else {
            unreachable!()
        };
        let DownloadState::Finished(path) = completed.state else {
            unreachable!()
        };
        assert_eq!(completed.id, d.id);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "Downloaded file");

        send(Command::Activate(named("Next")));
        page(browser, |p| has(p, "test=first"));
        send(Command::Activate(password));
        wait(
            browser,
            |e| matches!(e,Event::Error(code) if code=="STALE_ELEMENT"),
        );
        send(Command::Viewport {
            jpeg_height: None,
            width: 800,
            height: 480,
            mode: ViewMode::Graphics,
            visible: true,
        });
        let Event::Frame(frame) = wait(browser, |e| matches!(e, Event::Frame(_))) else {
            unreachable!()
        };
        for action in [Pointer::Press, Pointer::Release] {
            send(Command::Pointer {
                frame: frame.id,
                x: 40,
                y: 20,
                action,
            });
        }
        page(browser, |p| p.title == "Clicked");
        // Discard click frames already waiting before the zoom request.
        while browser.try_recv().is_some() {}
        send(Command::Zoom(125));
        let Event::Frame(zoomed) = wait(browser, |e| matches!(e, Event::Frame(_))) else {
            unreachable!()
        };
        for action in [Pointer::Press, Pointer::Release] {
            send(Command::Pointer {
                frame: zoomed.id,
                x: zoomed.width * 40 / 800,
                y: zoomed.height * 152 / 480,
                action,
            });
        }
        send(Command::Text("山河".into()));
        for key in ["a", "Backspace", "l", "Enter"] {
            send(Command::Key {
                key: key.into(),
                modifiers: 0,
            });
        }
        page(browser, |p| p.title == "山河l");
        send(Command::Viewport {
            jpeg_height: None,
            width: 800,
            height: 480,
            mode: ViewMode::Text,
            visible: true,
        });
        page(browser, |p| p.items.iter().any(|i| i.value == "山河l"));
        send(Command::Back);
        page(browser, |p| has(p, "你好"));
        send(Command::Forward);
        page(browser, |p| has(p, "test=first"));
        send(Command::NewTab(url.to_owned()));
        let second = page(browser, |p| p.tab != main.tab && has(p, "你好"));
        send(Command::SwitchTab(main.tab));
        page(browser, |p| p.tab == main.tab && has(p, "test=first"));
        send(Command::CloseTab(second.tab));
        send(Command::ClearSiteData);
        wait(browser, |e| matches!(e, Event::SiteDataCleared));
        send(Command::Navigate(format!("{url}next")));
        page(browser, |p| has(p, "Empty"));
        assert!(!path.exists());
    });
}

#[test]
#[ignore = "requires a real Chromium executable and local loopback"]
fn iframe_upload_uses_the_requesting_origin_and_original_control() {
    with_browser(|browser, url, root| {
        let other = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = other.local_addr().unwrap();
        let done = AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| serve(other, &done));
            let _stop = Stop(&done);
            let send = |command| browser.send(command).unwrap();
            send(Command::Navigate(format!(
                "{url}container?{}",
                address.port()
            )));
            page(browser, |p| p.title == "Frame ready");
            send(Command::Viewport {
                jpeg_height: None,
                width: 800,
                height: 480,
                mode: ViewMode::Graphics,
                visible: true,
            });
            let Event::Frame(frame) = wait(browser, |e| matches!(e, Event::Frame(_))) else {
                unreachable!()
            };
            for action in [Pointer::Press, Pointer::Release] {
                send(Command::Pointer {
                    frame: frame.id,
                    x: 25,
                    y: 16,
                    action,
                });
            }
            let Event::Upload(request) = wait(browser, |e| matches!(e, Event::Upload(_))) else {
                unreachable!()
            };
            assert_eq!(request.origin, format!("http://{address}"));
            assert!(!request.multiple);
            let file = root.join("fixture.txt");
            std::fs::write(&file, "fixture").unwrap();
            send(Command::Upload {
                id: request.id,
                paths: vec![file],
            });
            page(browser, |p| p.title == "Delivered");
            for action in [Pointer::Press, Pointer::Release] {
                send(Command::Pointer {
                    frame: frame.id,
                    x: 25,
                    y: 80,
                    action,
                });
            }
            page(browser, |p| p.title == "Button pressed");
            send(Command::Key {
                key: "k".into(),
                modifiers: 0,
            });
            page(browser, |p| p.title == "Key KeyK");
        });
    });
}

#[test]
#[ignore = "requires a real Chromium executable and local loopback"]
fn changed_focus_or_file_target_rejects_queued_input() {
    with_browser(|browser, url, root| {
        let send = |command| browser.send(command).unwrap();
        send(Command::Navigate(format!("{url}guarded")));
        let doc = page(browser, |p| has(p, "Change filter"));
        let item = |kind: Kind| doc.items.iter().find(|v| v.kind == kind).unwrap().id;
        let id = item(Kind::Password);
        send(Command::Activate(id));
        for command in [
            Command::Input {
                id,
                text: "private-123".into(),
            },
            Command::InputKey {
                id,
                key: "Enter".into(),
                modifiers: 0,
            },
            Command::InputCopy(id),
        ] {
            send(command);
            wait(browser, |e| matches!(e,Event::Error(v) if v=="STALE_INPUT"));
        }
        let choose = || {
            send(Command::Activate(item(Kind::File)));
            let Event::Upload(request) = wait(browser, |e| matches!(e, Event::Upload(_))) else {
                unreachable!()
            };
            assert_eq!(request.origin, url.trim_end_matches('/'));
            request.id
        };
        let text = root.join("safe.txt");
        let pdf = root.join("example.pdf");
        for file in [&text, &pdf] {
            std::fs::write(file, "fixture").unwrap();
        }
        send(Command::Upload {
            id: choose(),
            paths: vec![pdf.clone()],
        });
        wait(
            browser,
            |e| matches!(e,Event::Error(v) if v=="INVALID_UPLOAD"),
        );
        let id = choose();
        send(Command::Activate(item(Kind::Button)));
        page(browser, |p| p.title == "Changed");
        send(Command::Upload {
            id,
            paths: vec![text],
        });
        wait(
            browser,
            |e| matches!(e,Event::Error(v) if v=="INVALID_UPLOAD"),
        );
        let id = choose();
        send(Command::NewTab(url.to_owned()));
        page(browser, |p| p.tab != doc.tab && has(p, "你好"));
        send(Command::Upload {
            id,
            paths: vec![pdf],
        });
        wait(
            browser,
            |e| matches!(e,Event::Error(v) if v=="STALE_ELEMENT"),
        );
        send(Command::SwitchTab(doc.tab));
        let current = page(browser, |p| p.tab == doc.tab && has(p, "Change filter"));
        assert!(
            current
                .items
                .iter()
                .all(|it| it.kind != Kind::Input || it.value.is_empty())
        );
        assert_eq!(current.title, "Changed");
    });
}

#[test]
#[ignore = "requires a real Chromium executable and local loopback"]
fn a_background_prompt_waits_for_its_tab() {
    with_browser(|browser, url, _| {
        let send = |command| browser.send(command).unwrap();
        send(Command::Navigate(format!("{url}owner")));
        let owner = page(browser, |p| has(p, "Owner"));
        send(Command::NewTab(format!("{url}sender")));
        let sender = page(browser, |p| has(p, "Ask"));
        let item = |kind| sender.items.iter().find(|it| it.kind == kind).unwrap().id;
        send(Command::Activate(item(Kind::Button)));
        wait(browser, |event| {
            assert!(!matches!(event, Event::Dialog(_)));
            matches!(event, Event::Page(p) if p.tab==sender.tab && p.title=="Started")
        });
        let id = item(Kind::Input);
        send(Command::Activate(id));
        send(Command::Input {
            id,
            text: "Foreground".into(),
        });
        page(browser, |p| {
            p.tab == sender.tab && p.items.iter().any(|i| i.value == "Foreground")
        });
        send(Command::SwitchTab(owner.tab));
        let Event::Dialog(dialog) = wait(browser, |e| matches!(e, Event::Dialog(_))) else {
            unreachable!()
        };
        assert_eq!(dialog.tab, owner.tab);
        assert_eq!(dialog.origin, url.trim_end_matches('/'));
        assert_eq!(dialog.message, "Original tab");
        send(Command::SwitchTab(sender.tab));
        page(browser, |p| p.tab == sender.tab && has(p, "Ask"));
        send(Command::Dialog {
            id: dialog.id,
            accept: true,
            text: "Wrong tab".into(),
        });
        send(Command::SwitchTab(owner.tab));
        wait(
            browser,
            |e| matches!(e,Event::Dialog(repeated) if repeated == &dialog),
        );
        send(Command::Dialog {
            id: dialog.id,
            accept: true,
            text: "Confirmed".into(),
        });
        page(browser, |p| p.tab == owner.tab && p.title == "Confirmed");
    });
}

#[test]
#[ignore = "requires a real Chromium executable and local loopback"]
fn activating_graphics_during_a_new_tab_navigation_keeps_frames_arriving() {
    with_browser(|browser, url, _| {
        let send = |command| browser.send(command).unwrap();
        let viewport = |graphics, jpeg_height| Command::Viewport {
            jpeg_height,
            width: 944,
            height: 464,
            mode: if graphics {
                ViewMode::Graphics
            } else {
                ViewMode::Text
            },
            visible: true,
        };
        let mut tab = page(browser, |p| p.url == "about:blank").tab;
        for limit in [None, Some(540), Some(360)] {
            send(Command::NewTab(String::new()));
            tab = page(browser, |p| p.tab != tab && p.url == "about:blank").tab;
            send(viewport(false, limit));
            send(Command::Navigate(format!("{url}animated")));
            page(browser, |p| p.tab == tab && p.url.ends_with("/animated"));
            send(viewport(true, limit));
            page(browser, |p| {
                p.tab == tab && p.title == "Animated" && !p.loading
            });
            // One or two initial paint screenshots must not count as a running stream.
            let mut scaled = false;
            for _ in 0..4 {
                let Event::Frame(frame) =
                    wait(browser, |e| matches!(e, Event::Frame(f) if f.tab == tab))
                else {
                    unreachable!()
                };
                if limit.is_some() {
                    scaled |= frame.height.abs_diff(360) <= 3;
                    assert!(frame.rgba.is_empty());
                    assert!(
                        frame
                            .jpeg
                            .as_deref()
                            .unwrap()
                            .starts_with(&[0xff, 0xd8, 0xff])
                    );
                } else {
                    assert!(!frame.rgba.is_empty());
                    assert!(frame.jpeg.is_none());
                }
            }
            if limit == Some(360) {
                assert!(scaled, "the stream should use the requested smaller size");
            }
        }
    });
}

#[test]
#[ignore = "requires a real Chromium executable and local loopback"]
fn a_static_site_gets_a_frame_without_a_resize() {
    with_browser(|browser, url, _| {
        let send = |command| browser.send(command).unwrap();
        let viewport = |graphics, visible| Command::Viewport {
            jpeg_height: None,
            width: 960,
            height: 528,
            mode: if graphics {
                ViewMode::Graphics
            } else {
                ViewMode::Text
            },
            visible,
        };
        send(Command::Navigate(format!("{url}static")));
        send(viewport(false, true));
        let original = page(browser, |p| has(p, "Hello"));
        for _ in 0..2 {
            send(viewport(true, true));
            wait(
                browser,
                |e| matches!(e, Event::Frame(f) if f.width == 960 && f.height == 528),
            );
            send(viewport(true, false));
        }
        send(viewport(true, true));
        let Event::Frame(frame) = wait(browser, |e| matches!(e, Event::Frame(_))) else {
            unreachable!()
        };
        send(Command::Key {
            key: "m".into(),
            modifiers: 0,
        });
        let updated = page(browser, |p| p.url.ends_with("#state"));
        assert_eq!(updated.document, original.document);
        send(Command::Reload);
        page(browser, |p| {
            p.tab == original.tab && p.document != original.document
        });
        wait(browser, |e| matches!(e,Event::Frame(f) if f.id!=frame.id));
    });
}

#[test]
#[ignore = "requires a real Chromium executable and local loopback"]
fn text_view_follows_deep_client_rendered_content() {
    with_browser(|browser, url, _| {
        browser
            .send(Command::Navigate(format!("{url}dynamic")))
            .unwrap();
        let loaded = page(browser, |p| {
            p.url.ends_with("/feed") && has(p, "Timeline ready")
        });
        assert!(
            loaded
                .items
                .iter()
                .any(|item| item.text == "Read more" && item.interactive())
        );
    });
}

#[test]
#[ignore = "requires a real Chromium executable and local loopback"]
fn access_errors_keep_the_status_and_any_page_for_manual_verification() {
    with_browser(|browser, url, _| {
        for (path, expected, heading) in [
            ("limit", "HTTP_429", "Check the request"),
            ("denied", "HTTP_403", "Access denied"),
            ("empty-denied", "HTTP_403", ""),
        ] {
            browser
                .send(Command::Navigate(format!("{url}{path}")))
                .unwrap();
            wait(
                browser,
                |event| matches!(event, Event::Error(code) if code == expected),
            );
            page(browser, |p| {
                p.url.ends_with(path) && (heading.is_empty() || has(p, heading))
            });
        }
        browser
            .send(Command::Navigate(format!("{url}static")))
            .unwrap();
        page(browser, |p| has(p, "Hello"));
    });
}

#[test]
#[ignore = "requires a real Chromium executable and local loopback"]
fn fullscreen_player_receives_double_click_mouse_motion_and_escape() {
    with_browser(|browser, url, _| {
        let send = |c| browser.send(c).unwrap();
        send(Command::Navigate(format!("{url}fullscreen")));
        page(browser, |p| has(p, "Player"));
        send(Command::Viewport {
            jpeg_height: None,
            width: 800,
            height: 480,
            mode: ViewMode::Graphics,
            visible: true,
        });
        let Event::Frame(frame) = wait(browser, |e| matches!(e, Event::Frame(_))) else {
            unreachable!()
        };
        for action in [
            Pointer::Press,
            Pointer::Release,
            Pointer::DoublePress,
            Pointer::Release,
        ] {
            send(Command::Pointer {
                frame: frame.id,
                x: 50,
                y: 25,
                action,
            });
        }
        let Event::Frame(full) = wait(
            browser,
            |e| matches!(e, Event::Frame(f) if f.rgba[0] < 40 && f.rgba[2] > 210),
        ) else {
            unreachable!()
        };
        for x in [200, 215] {
            send(Command::Pointer {
                frame: full.id,
                x,
                y: 140,
                action: Pointer::Move,
            });
        }
        wait(
            browser,
            |e| matches!(e, Event::Frame(f) if f.rgba[0] < 40 && f.rgba[1] > 210),
        );
        send(Command::Key {
            key: "Escape".into(),
            modifiers: 0,
        });
        page(browser, |p| p.title == "Exited");
        for (key, expected) in [
            ("Escape", "Escape Escape 27"),
            ("F8", "F8 F8 119"),
            ("Insert", "Insert Insert 45"),
        ] {
            send(Command::Key {
                key: key.into(),
                modifiers: 0,
            });
            page(browser, |p| p.title == expected);
        }
    });
}

#[test]
#[ignore = "requires a real Chromium executable and local loopback"]
fn viewport_and_errors() {
    with_browser(|browser, url, _| {
        let send = |c| browser.send(c).unwrap();
        send(Command::Navigate(format!("{url}animated")));
        page(browser, |p| has(p, "Motion"));
        let viewport = |visible| Command::Viewport {
            jpeg_height: None,
            width: 800,
            height: 480,
            mode: ViewMode::Graphics,
            visible,
        };
        send(viewport(true));
        let Event::Frame(displayed) = wait(browser, |e| matches!(e, Event::Frame(_))) else {
            unreachable!()
        };
        wait(
            browser,
            |e| matches!(e,Event::Frame(newer) if newer.id != displayed.id),
        );
        for action in [Pointer::Press, Pointer::Release] {
            send(Command::Pointer {
                frame: displayed.id,
                x: 50,
                y: 25,
                action,
            });
        }
        page(browser, |p| p.title == "Clicked 1");
        send(viewport(false));
        send(Command::Find {
            text: "Motion".into(),
            backwards: false,
        });
        wait(browser, |e| matches!(e, Event::Found(true)));
        thread::sleep(Duration::from_millis(360));
        while let Some(event) = browser.try_recv() {
            assert!(!matches!(event, Event::Frame(_)))
        }
        send(viewport(true));
        let Event::Frame(current) = wait(browser, |e| matches!(e, Event::Frame(_))) else {
            unreachable!()
        };
        send(Command::Pointer {
            frame: current.id,
            x: 50,
            y: 25,
            action: Pointer::Press,
        });
        send(Command::CancelPointer);
        send(Command::Pointer {
            frame: current.id,
            x: 50,
            y: 25,
            action: Pointer::Release,
        });
        // Only the current viewport can receive an interaction after being hidden.
        for frame in [displayed.id, current.id] {
            for action in [Pointer::Press, Pointer::Release] {
                send(Command::Pointer {
                    frame,
                    x: 50,
                    y: 25,
                    action,
                });
            }
        }
        send(Command::Key {
            key: "ArrowRight".into(),
            modifiers: 0,
        });
        let count = page(browser, |p| p.title.starts_with("Count "));
        assert_eq!(count.title, "Count 2");
        send(Command::Navigate("file:///local/fixture.txt".into()));
        wait(
            browser,
            |e| matches!(e,Event::Error(code) if code=="UNSUPPORTED_URL"),
        );
        let closed = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        send(Command::Navigate(format!("http://{closed}/")));
        wait(
            browser,
            |e| matches!(e,Event::Error(code) if code.starts_with("net::ERR_")),
        );
        send(Command::Viewport {
            jpeg_height: None,
            width: 800,
            height: 480,
            mode: ViewMode::Text,
            visible: true,
        });
        send(Command::Navigate(url.into()));
        page(browser, |p| has(p, "你好"));
    });
}
