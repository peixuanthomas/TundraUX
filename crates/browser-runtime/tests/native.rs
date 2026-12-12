use browser_runtime::{Browser, Command, DownloadState, Event, Kind, Page, Pointer};
use std::io::{Read, Write};
use std::net::TcpListener;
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
const ANIMATED: &str = r#"<!doctype html><title>Animated</title><body><h1>Motion</h1>
<script>let n=0;setInterval(()=>document.body.style.backgroundColor='hsl('+(++n*8)+' 50% 80%)',25)</script>"#;

fn serve(listener: TcpListener, stop: &AtomicBool) {
    listener.set_nonblocking(true).unwrap();
    while !stop.load(Ordering::Relaxed) {
        let Ok((mut stream, _)) = listener.accept() else {
            thread::sleep(Duration::from_millis(5));
            continue;
        };
        stream
            .set_read_timeout(Some(Duration::from_millis(400)))
            .unwrap();
        let mut request = [0; 4096];
        let Ok(n) = stream.read(&mut request) else {
            continue;
        };
        let request = String::from_utf8_lossy(&request[..n]);
        let (headers, body) = match request.split_ascii_whitespace().nth(1) {
            Some("/") => ("Content-Type: text/html", MAIN),
            Some("/next") => ("Content-Type: text/html", NEXT),
            Some("/animated") => ("Content-Type: text/html", ANIMATED),
            Some("/static") => (
                "Content-Type: text/html",
                "<title>Host Test</title><h1>Hello</h1><input value=sample>",
            ),
            Some("/download") => (
                "Content-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"result.txt\"",
                "Downloaded file",
            ),
            _ => ("Content-Type: text/plain", ""),
        };
        let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\n{headers}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
    }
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

fn with_browser(run: impl FnOnce(&Browser, &str, &std::path::Path)) {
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
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let done = AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(|| serve(listener, &done));
        let _stop = Stop(&done);
        let browser = Browser::start(
            &watchdog,
            executable(),
            root.join("profile"),
            root.join("downloads"),
        )
        .unwrap();
        run(&browser, &url, &root);
        browser.shutdown();
        assert_eq!(
            std::fs::read_dir(root.join("downloads")).unwrap().count(),
            0
        );
    });
    runtime.shutdown().unwrap();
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
        send(Command::Text("中文输入".into()));
        page(browser, |p| {
            p.focused == Some(query)
                && p.caret == Some(4)
                && p.items.iter().any(|v| v.value == "中文输入")
        });

        let password = item(&Kind::Password);
        send(Command::Activate(password));
        send(Command::Text("private-123".into()));
        page(browser, |p| {
            p.focused == Some(password) && p.items.iter().any(|v| v.value == "***********")
        });
        send(Command::Key {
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
        send(Command::SetValue {
            id: select.id,
            value: "blue".into(),
        });
        page(browser, |p| has(p, "blue"));
        send(Command::Activate(named("Prompt")));
        let Event::Dialog(dialog) = wait(browser, |e| matches!(e, Event::Dialog(_))) else {
            unreachable!()
        };
        assert_eq!(dialog.message, "Example");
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
            width: 800,
            height: 480,
            graphics: true,
            visible: true,
        });
        let Event::Frame(frame) = wait(browser, |e| matches!(e, Event::Frame(_))) else {
            unreachable!()
        };
        assert_eq!(frame.rgba.len(), (frame.width * frame.height * 4) as usize);
        for action in [Pointer::Press, Pointer::Release] {
            send(Command::Pointer {
                frame: frame.id,
                x: 40,
                y: 20,
                action,
            });
        }
        page(browser, |p| p.title == "Clicked");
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
            width: 800,
            height: 480,
            graphics: false,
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
fn a_static_site_gets_a_frame_without_a_resize() {
    with_browser(|browser, url, _| {
        let send = |command| browser.send(command).unwrap();
        let viewport = |graphics, visible| Command::Viewport {
            width: 960,
            height: 528,
            graphics,
            visible,
        };
        send(Command::Navigate(format!("{url}static")));
        send(viewport(false, true));
        page(browser, |p| has(p, "Hello"));
        for _ in 0..2 {
            send(viewport(true, true));
            wait(
                browser,
                |e| matches!(e, Event::Frame(f) if f.width == 960 && f.height == 528),
            );
            send(viewport(true, false));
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
            width: 800,
            height: 480,
            graphics: true,
            visible,
        };
        send(viewport(true));
        wait(browser, |e| matches!(e, Event::Frame(_)));
        wait(browser, |e| matches!(e, Event::Frame(_)));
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
        wait(browser, |e| matches!(e, Event::Frame(_)));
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
            width: 800,
            height: 480,
            graphics: false,
            visible: true,
        });
        send(Command::Navigate(url.into()));
        page(browser, |p| has(p, "你好"));
    });
}
