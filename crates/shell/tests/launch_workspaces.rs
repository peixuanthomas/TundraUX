//! Each run owns fresh TundraUX user directories.
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const CLI: &str = env!("CARGO_BIN_EXE_tundra-shell");

#[cfg(target_os = "macos")]
fn test_home() -> PathBuf {
    // A reboot can switch users. Both accounts must see the same isolated startup fixture.
    thread_local! {
        static HOME: tempfile::TempDir = {
            let home = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
            fs::create_dir(home.path().join(".Trash")).unwrap();
            home
        };
    }
    HOME.with(|home| home.path().to_owned())
}

struct User {
    name: String,
    root: PathBuf,
}

impl User {
    fn new(label: &str) -> Self {
        let name = format!(
            "launch-test-{label}-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let options = platform::LaunchOptions {
            user: Some(name.clone()),
            ..Default::default()
        };
        #[cfg(target_os = "macos")]
        let base = platform::build_macos_app_paths(test_home(), std::env::temp_dir()).unwrap();
        #[cfg(not(target_os = "macos"))]
        let base = platform::native_platform().app_paths().unwrap();
        let paths = options.select_paths(base).unwrap();
        let root = paths.owned_config_path().parent().unwrap().to_owned();
        assert_eq!(
            root.parent().unwrap().file_name().unwrap(),
            "TundraUX-users"
        );
        assert!(!root.exists());
        Self { name, root }
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new(CLI);
        cmd.args(["--user", &self.name]);
        #[cfg(target_os = "macos")]
        cmd.env("HOME", test_home());
        cmd
    }

    fn cli(&self, args: &[&str]) -> std::process::Output {
        self.command().args(args).output().unwrap()
    }

    fn ui(&self, args: &[&str]) -> Value {
        let out = self.command().arg("ui").args(args).output().unwrap();
        serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&out.stderr)))
    }

    fn snapshot(&self) -> Value {
        self.ui(&["snapshot"])["snapshot"].clone()
    }

    fn until(&self, expected: &str, check: impl Fn(&Value) -> bool) -> Value {
        let start = Instant::now();
        loop {
            let frame = self.snapshot();
            if check(&frame) {
                return frame;
            }
            assert!(
                start.elapsed() < Duration::from_secs(45),
                "waiting for {expected}: {}",
                frame["nodes"]
                    .as_array()
                    .map(|nodes| nodes
                        .iter()
                        .filter_map(|n| n["id"].as_str())
                        .collect::<Vec<_>>())
                    .unwrap_or_default()
                    .join(", ")
            );
            std::thread::sleep(Duration::from_millis(180));
        }
    }

    fn home(&self) -> Value {
        self.until("Home", |frame| {
            let Some(nodes) = frame["nodes"].as_array() else {
                return false;
            };
            if nodes
                .iter()
                .any(|n| n["id"].as_str().unwrap().starts_with("modal/") && n["actionable"] == true)
            {
                self.ui(&["key", "Enter"]);
            } else if frame["page"] == "FirstRunSetup" {
                self.ui(&["key", "F10"]);
            } else if frame["page"] == "Home" {
                return true;
            }
            false
        })
    }

    fn setup_step(&self, option: &str) -> Value {
        self.until(option, |frame| {
            frame["page"] == "FirstRunSetup" && setup_option(frame, option).is_some()
        })
    }

    fn open(&self, name: &str, double: bool) {
        // A restored window can show its previous frame before it accepts input.
        let frame = self.until(name, |frame| actionable_id(frame, name).is_some());
        let mut args = vec!["click", "--id", actionable_id(&frame, name).unwrap()];
        if double {
            args.push("--double");
        }
        assert_eq!(self.ui(&args)["ok"], true, "click {name}");
    }

    fn start(&self, config: Option<&Path>) -> Terminal {
        self.start_with_motion(config, "reduced")
    }

    fn start_with_motion(&self, config: Option<&Path>, motion: &str) -> Terminal {
        let shell = Path::new(CLI);
        let mut cmd = CommandBuilder::new(shell);
        #[cfg(target_os = "macos")]
        cmd.env("HOME", test_home());
        cmd.args([
            "--user",
            &self.name,
            "--set",
            "automation.enabled=true",
            "--set",
            "language=en-US",
            "--set",
            &format!("appearance.motion_preference={motion}"),
        ]);
        if let Some(path) = config {
            cmd.cwd(path.parent().unwrap());
            cmd.arg("--config");
            cmd.arg(path.file_name().unwrap());
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: 40,
                cols: 140,
                pixel_width: 0,
                pixel_height: 0,
            })
            .unwrap();
        let child = pair.slave.spawn_command(cmd).unwrap();
        #[cfg(windows)]
        let mut input = pair.master.take_writer().unwrap();
        let mut reader = pair.master.try_clone_reader().unwrap();
        std::thread::spawn(move || {
            use std::io::Read;
            let mut buffer = [0; 8192];
            let mut tail = Vec::new();
            while let Ok(count) = reader.read(&mut buffer) {
                if count == 0 {
                    break;
                }
                #[cfg(windows)]
                let old_len = tail.len();
                tail.extend_from_slice(&buffer[..count]);
                #[cfg(windows)]
                if tail[old_len.saturating_sub(3)..]
                    .windows(4)
                    .any(|s| s == b"\x1b[6n")
                {
                    // ConPTY waits for the hosting terminal to report its initial cursor position.
                    use std::io::Write;
                    let _ = input.write_all(b"\x1b[1;1R");
                    let _ = input.flush();
                }
                if tail.len() > 16384 {
                    tail.drain(..tail.len() - 8192);
                }
            }
            if !tail.contains(&0x1b) || tail.len() < 2048 {
                eprintln!("Shell output: {}", String::from_utf8_lossy(&tail));
            }
        });
        Terminal {
            child,
            _master: pair.master,
        }
    }
}

fn actionable_id<'a>(frame: &'a Value, name: &str) -> Option<&'a str> {
    let node = frame["nodes"].as_array()?.iter().find(|node| {
        node["name"]
            .as_str()
            .is_some_and(|label| label.contains(name))
            && node["actionable"] == true
    })?;
    node["id"].as_str()
}

fn setup_option<'a>(frame: &'a Value, name: &str) -> Option<&'a Value> {
    let id = format!("page/setup.{name}");
    frame["nodes"]
        .as_array()?
        .iter()
        .find(|node| node["id"] == id)
}

struct Terminal {
    child: Box<dyn portable_pty::Child + Send + Sync>,
    _master: Box<dyn portable_pty::MasterPty + Send>,
}
impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for User {
    fn drop(&mut self) {
        if self.root.exists() {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

#[test]
fn settings_edits_the_selected_toml_and_rejects_an_invalid_draft() {
    let user = User::new("config-editor");
    fs::create_dir_all(&user.root).unwrap();
    let config = user.root.join("selected settings.toml");
    let original =
        "schema_version = 3\n# selected file\n[file_associations]\ntoml = 'system_default'\n";
    fs::write(&config, original).unwrap();
    let _terminal = user.start(Some(&config));
    user.home();
    user.open("Settings", false);
    user.open("System", false);
    let settings = user.snapshot()["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|node| {
            let id = node["id"].as_str()?;
            (id.contains("workspace.taskbar.") && !id.ends_with(".close")).then(|| id.to_string())
        })
        .expect("Settings taskbar button");
    for key in ["Enter", "End", "Up", "Enter"] {
        assert_eq!(user.ui(&["key", key])["ok"], true, "{key}");
    }
    user.until("selected file in Editor", |frame| {
        frame["page"] == "Editor" && frame["lines"].to_string().contains("selected file")
    });
    let save = |text: &str| {
        assert_eq!(user.ui(&["key", "a", "--modifiers", "ctrl"])["ok"], true);
        assert_eq!(user.ui(&["text", text])["ok"], true);
        assert_eq!(user.ui(&["key", "s", "--modifiers", "ctrl"])["ok"], true);
    };
    save("schema_version = 3\n[editor");
    user.until("warning with TOML position", |frame| {
        let lines = frame["lines"].to_string();
        lines.contains("ignored") && lines.contains("line 2")
    });
    assert_eq!(fs::read_to_string(&config).unwrap(), original);
    user.ui(&["key", "Enter"]);
    let valid = "schema_version = 3\n# changed\n[file_associations]\nmp3 = 'editor'";
    save(valid);
    user.until("saved Editor revision", |frame| {
        frame["lines"].to_string().contains("Saved ")
            && fs::read_to_string(&config).unwrap() == valid
    });
    assert_eq!(user.ui(&["click", "--id", &settings])["ok"], true);
    user.until("Settings again", |frame| frame["page"] == "Settings");
    user.open("Default apps", false);
    user.ui(&["key", "Enter"]);
    user.ui(&["text", ".mp3"]);
    user.until("updated MP3 handler", |frame| {
        frame["lines"].as_array().is_some_and(|lines| {
            lines.iter().any(|line| {
                let text = line.as_str().unwrap();
                text.contains(".mp3") && text.contains("Built-in editor")
            })
        })
    });
}

#[cfg(unix)]
#[test]
fn default_apps_updates_a_running_explorer_and_launches_one_terminal_per_selection() {
    let user = User::new("file-apps");
    let folder = user.root.join("test audio");
    fs::create_dir_all(&folder).unwrap();
    let paths = [folder.join("01 first.flac"), folder.join("02 second's.mp3")];
    for path in &paths {
        fs::write(path, "").unwrap();
    }
    let script = user.root.join("record arguments.sh");
    fs::write(
        &script,
        "printf 'start\\n' >> \"$0.log\"\nprintf '%s\\n' \"$@\" >> \"$0.log\"\n",
    )
    .unwrap();
    let command = format!(
        "/bin/sh {} {{file}}",
        shell_words::quote(script.to_str().unwrap())
    );
    let config = user.root.join("selected.toml");
    fs::write(&config, "schema_version = 3\n").unwrap();
    let _terminal = user.start(Some(&config));
    user.home();
    user.open("Explorer", false);
    user.until("Explorer", |frame| frame["page"] == "Explorer");
    user.ui(&["key", "l", "--modifiers", "ctrl"]);
    user.ui(&["key", "a", "--modifiers", "ctrl"]);
    user.ui(&["text", folder.to_str().unwrap()]);
    user.ui(&["key", "Enter"]);
    let tracks = |f: &Value| f["page"] == "Explorer" && f["lines"].to_string().contains("01 first");
    user.until("audio files", tracks);
    user.open("Minimize", false);
    user.home();
    user.open("Settings", false);
    user.open("Default apps", false);
    user.ui(&["key", "Enter"]);
    user.ui(&["text", "Music"]);
    user.until("filtered audio formats", |frame| {
        frame["lines"].to_string().contains(".mp3")
    });
    user.ui(&["key", "Tab"]);
    for (index, _) in tundra_sdk::associations::AUDIO_EXTENSIONS
        .iter()
        .enumerate()
    {
        if index > 0 {
            user.ui(&["key", "Down"]);
        }
        user.ui(&["key", "Space"]);
    }
    assert_eq!(
        user.ui(&["click", "--id", "page/settings.default-apps.edit"])["ok"],
        true
    );
    user.ui(&["key", "End"]);
    user.ui(&["key", "Enter"]);
    user.ui(&["text", &command]);
    user.ui(&["key", "Enter"]);
    user.until("saved associations", |_| {
        let data = fs::read_to_string(&config).unwrap();
        let settings: storage::StorageConfig = toml::from_str(&data).unwrap();
        settings.file_associations.len() == tundra_sdk::associations::AUDIO_EXTENSIONS.len()
    });
    user.open("Minimize", false);
    user.home();
    user.open("Explorer", false);
    user.until("previous folder", tracks);
    user.ui(&["key", "a", "--modifiers", "ctrl"]);
    user.ui(&["key", "Enter"]);
    let output = user.root.join("record arguments.sh.log");
    user.until("command completion", |frame| {
        output.is_file() && tracks(frame)
    });
    assert_eq!(
        fs::read_to_string(output).unwrap(),
        format!("start\n{}\n{}\n", paths[0].display(), paths[1].display())
    );
}

#[test]
fn command_line_opens_new_windows_and_keeps_the_original_prompt() {
    let user = User::new("open");
    fs::create_dir_all(&user.root).unwrap();
    let config = user.root.join("open.toml");
    fs::write(
        &config,
        r#"schema_version = 3
[[launcher.entries]]
id = "sample"
[launcher.entries.custom]
name = "测试 Tool"
command = "echo CUSTOM_WINDOW"
wait_for_enter = true
"#,
    )
    .unwrap();
    let _terminal = user.start(Some(&config));
    user.home();
    user.open("Launcher", false);
    user.open("Command Line", true);
    let prompt = user.until("Command Line prompt", |f| {
        f["page"] == "CommandLine" && f["lines"].to_string().contains(" >>")
    });
    let title = |frame: &Value| {
        frame["nodes"].as_array()?.iter().find(|node| {
            node["id"]
                .as_str()
                .is_some_and(|id| id.contains("workspace.title."))
                && node["selected"] == true
        })?["id"]
            .as_str()
            .map(str::to_owned)
    };
    let source = title(&prompt).unwrap();
    let submit = |command: &str| {
        assert_eq!(user.ui(&["text", command])["ok"], true);
        assert_eq!(user.ui(&["key", "Enter"])["ok"], true);
    };
    let refocus = || {
        assert_eq!(user.ui(&["click", "--id", &source])["ok"], true);
        user.until("original prompt", |f| title(f).as_ref() == Some(&source));
    };
    submit("/open missing-app");
    user.until("unknown app", |f| {
        f["lines"].to_string().contains("No available app")
    });
    let mut previous = None;
    for (app, page, reuse) in [
        ("settings", "Settings", false),
        ("Settings", "Settings", false),
        ("browser", "Browser", false),
        ("browser", "Browser", true),
    ] {
        submit(&format!("/open {app}"));
        let opened = user.until(app, |f| f["page"] == page && title(f).is_some());
        assert!(
            opened["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|node| node["id"] == source)
        );
        let target = title(&opened).unwrap();
        assert_ne!(target, source);
        assert_eq!(previous.as_ref() == Some(&target), reuse);
        previous = Some(target);
        refocus();
    }
    for command in ["/open \"测试 Tool\"", "/open sample"] {
        submit(command);
        let opened = user.until("custom app", |f| {
            f["lines"].to_string().contains("CUSTOM_WINDOW") && title(f).is_some()
        });
        let target = title(&opened).unwrap();
        assert_ne!(target, source);
        assert_ne!(previous.as_ref(), Some(&target));
        previous = Some(target);
        refocus();
    }
    submit("/help");
    user.until("original prompt still accepts commands", |f| {
        f["lines"].to_string().contains("TundraUX commands")
    });
}

#[test]
fn command_line_restarts_with_new_launch_options_and_shuts_down_only_its_session() {
    let source = User::new("lifecycle-source");
    let target = User::new("lifecycle-target");
    let independent = User::new("lifecycle-independent");
    let mut terminal = source.start(None);
    let _other_terminal = independent.start(None);
    let source_session = source.home()["session"].clone();
    let independent_session = independent.home()["session"].clone();
    let open_command_line = |user: &User| {
        user.home();
        user.until("Launcher entry", |frame| {
            frame["nodes"].as_array().is_some_and(|nodes| {
                nodes
                    .iter()
                    .any(|node| node["name"] == "Launcher" && node["actionable"] == true)
            })
        });
        user.open("Launcher", false);
        user.until("Command Line entry", |frame| {
            frame["page"] == "Launcher"
                && frame["nodes"].as_array().is_some_and(|nodes| {
                    nodes
                        .iter()
                        .any(|node| node["name"] == "Command Line" && node["actionable"] == true)
                })
        });
        user.open("Command Line", true);
        user.until("Command Line prompt", |frame| {
            frame["page"] == "CommandLine" && frame["lines"].to_string().contains(" >>")
        });
    };
    let submit = |user: &User, command: &str| {
        assert_eq!(user.ui(&["text", command])["ok"], true);
        assert_eq!(user.ui(&["key", "Enter"])["ok"], true);
    };
    open_command_line(&source);
    submit(&source, "/reboot --delay -1");
    source.until("invalid delay", |frame| {
        frame["lines"].to_string().contains("--delay requires")
    });
    assert_eq!(source.snapshot()["session"], source_session);

    let cancel_start = Instant::now();
    submit(&source, "/shutdown --delay 10");
    let waiting = source.until("cancelable shutdown delay", |frame| {
        frame["lines"]
            .to_string()
            .contains("Closing TundraUX in 10 seconds")
    });
    let close = waiting["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| {
            node["actionable"] == true
                && node["id"]
                    .as_str()
                    .is_some_and(|id| id.contains("workspace.close."))
        })
        .unwrap();
    assert_eq!(
        source.ui(&["click", "--id", close["id"].as_str().unwrap()])["ok"],
        true
    );
    let confirmation = source.until("Command Line close confirmation", |frame| {
        frame["nodes"].as_array().is_some_and(|nodes| {
            nodes.iter().any(|node| {
                node["id"]
                    .as_str()
                    .is_some_and(|id| id.ends_with(".action.stop-and-close"))
                    && node["actionable"] == true
            })
        })
    });
    let confirm = confirmation["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| {
            node["id"]
                .as_str()
                .is_some_and(|id| id.ends_with(".action.stop-and-close"))
        })
        .unwrap();
    assert_eq!(
        source.ui(&["click", "--id", confirm["id"].as_str().unwrap()])["ok"],
        true
    );
    source.until("Command Line closed", |frame| {
        !frame.is_null() && frame["page"] != "CommandLine"
    });
    std::thread::sleep(Duration::from_secs(11).saturating_sub(cancel_start.elapsed()));
    assert_eq!(source.snapshot()["session"], source_session);
    open_command_line(&source);

    let start = Instant::now();
    submit(&source, "/reboot --delay 2");
    source.until("restart delay", |frame| {
        frame["lines"]
            .to_string()
            .contains("Restarting TundraUX in 2 seconds")
    });
    let restarted = source.until("restarted session", |frame| {
        !frame["session"].is_null() && frame["session"] != source_session
    });
    assert!(start.elapsed() >= Duration::from_secs(2));
    assert_ne!(restarted["session"], independent_session);
    assert_eq!(independent.snapshot()["session"], independent_session);

    fs::create_dir_all(&target.root).unwrap();
    let path = target.root.join("next config.toml");
    fs::write(&path, "schema_version = 3\n").unwrap();
    open_command_line(&source);
    let quoted_path = shlex::try_quote(path.to_str().unwrap()).unwrap();
    submit(
        &source,
        &format!(
            "/reboot --delay 2 --user {} --config {} --set automation.enabled=true --set language=en-US --set appearance.motion_preference=reduced --set top_bar.show_time=false",
            target.name, quoted_path
        ),
    );
    target.home();
    assert!(source.snapshot().is_null());
    assert_eq!(independent.snapshot()["session"], independent_session);
    open_command_line(&target);
    submit(&target, "/config get top_bar.show_time");
    target.until("next-run override", |frame| {
        let lines = frame["lines"].to_string();
        lines.contains("false") && lines.contains("Set by launch options")
    });

    submit(&target, "/shutdown --delay 2");
    target.until("shutdown delay", |frame| {
        frame["lines"]
            .to_string()
            .contains("Closing TundraUX in 2 seconds")
    });
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(status) = terminal.child.try_wait().unwrap() {
            assert!(status.success(), "{status:?}");
            break;
        }
        assert!(Instant::now() < deadline, "TundraUX did not shut down");
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(target.snapshot().is_null());
    assert_eq!(independent.snapshot()["session"], independent_session);
}

#[test]
fn browser_settings_open_with_pending_status_and_return_to_the_browser() {
    let user = User::new("browser-settings");
    let terminal = user.start(None);
    user.home();
    user.open("Launcher", false);
    user.until("Launcher", |frame| frame["page"] == "Launcher");
    user.open("Browser", true);
    for rows in [40, 20] {
        if rows == 20 {
            terminal
                ._master
                .resize(PtySize {
                    rows,
                    cols: 140,
                    pixel_width: 0,
                    pixel_height: 0,
                })
                .unwrap();
        }
        user.until("Browser settings button", |frame| {
            frame["height"] == rows
                && frame["nodes"].as_array().is_some_and(|nodes| {
                    nodes.iter().any(|n| {
                        n["id"]
                            .as_str()
                            .is_some_and(|id| id.ends_with("web.settings"))
                    })
                })
        });
        user.open("Browser settings", false);
        let settings = user.until("Browser settings", |frame| {
            let text = frame["lines"].to_string();
            assert!(!text.contains("Could not open the window"), "{text}");
            text.contains("Search engine") && text.contains("Google")
        });
        let close = settings["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|node| {
                node["actionable"] == true
                    && node["id"]
                        .as_str()
                        .is_some_and(|id| id.contains("workspace.close."))
            })
            .max_by_key(|node| node["rect"]["y"].as_u64())
            .expect("Settings close button");
        assert_eq!(close["rect"]["y"].as_u64().unwrap() > 10, rows == 40);
        user.ui(&["click", "--id", close["id"].as_str().unwrap()]);
        user.until("Browser after closing Settings", |frame| {
            frame["page"] == "Browser" && !frame["lines"].to_string().contains("Search engine")
        });
    }
    user.open("Minimize", false);
    user.home();
    user.open("Settings", false);
    user.until("Settings while Browser is minimized", |frame| {
        frame["page"] == "Settings" && frame["lines"].to_string().contains("Application settings")
    });
}

#[test]
fn taskbar_title_toggles_the_same_window_with_both_motion_settings() {
    for motion in ["full", "reduced"] {
        let user = User::new("taskbar");
        let _terminal = user.start_with_motion(None, motion);
        user.home();
        user.open("Settings", false);
        let ready = |frame: &Value| {
            frame["page"] == "Settings" && actionable_id(frame, "Minimize").is_some()
        };
        let frame = user.until("Settings window", ready);
        let title = frame["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find_map(|node| {
                let id = node["id"].as_str()?;
                (id.contains("workspace.taskbar.") && !id.ends_with(".close")).then_some(id)
            })
            .unwrap();
        let toggle = || assert_eq!(user.ui(&["click", "--id", title])["ok"], true);
        user.open("Minimize", false);
        user.home();
        toggle();
        user.until("restored Settings", ready);
        toggle();
        user.home();
        toggle();
        user.until("Settings after second restore", ready);
    }
}

#[test]
fn explorer_keyboard_returns_its_space_to_the_window_bar_while_open() {
    fn rect(frame: &Value, id: &str) -> Option<shell_control::Rect> {
        let node = frame["nodes"]
            .as_array()?
            .iter()
            .find(|node| node["id"] == id)?;
        serde_json::from_value(node["rect"].clone()).ok()
    }

    let user = User::new("keyboard");
    let _terminal = user.start(None);
    user.home();
    user.open("Explorer", false);
    let show_id = "keyboard/input.keyboard";
    let collapsed = || {
        user.until("Explorer keyboard button", |frame| {
            frame["page"] == "Explorer" && rect(frame, show_id).is_some()
        })
    };
    let frame = collapsed();
    let bar = rect(&frame, "workspace-taskbar").unwrap();
    let button = rect(&frame, show_id).unwrap();
    assert_eq!((bar.x + bar.width, bar.y), (button.x, button.y));
    assert_eq!(frame["width"], button.x + button.width);
    assert_eq!(frame["height"], button.y + button.height);
    assert_eq!(user.ui(&["click", "--id", show_id])["ok"], true);
    let expanded = user.until("Hide keyboard", |frame| {
        frame["lines"].as_array().is_some_and(|lines| {
            lines
                .iter()
                .any(|line| line.as_str().unwrap().contains("Hide keyboard"))
        })
    });
    assert!(rect(&expanded, show_id).is_none());
    assert_eq!(
        expanded["width"],
        rect(&expanded, "workspace-taskbar").unwrap().width
    );
    user.open("Hide keyboard", false);
    assert_eq!(rect(&collapsed(), "workspace-taskbar"), Some(bar));
}

#[test]
fn named_users_run_together_and_keep_their_settings_on_restart_and_reset() {
    let a = User::new("测试");
    let b = User::new("second");
    let external = b.root.join("demo.toml");
    fs::create_dir_all(&b.root).unwrap();
    let external_config =
        "schema_version = 3\n[appearance]\ncolor_scheme = 'night'\nborder_shape = 'square'\n";
    fs::write(&external, external_config).unwrap();
    let _second = b.start(None);
    let first = a.start(Some(&external));
    a.setup_step("language.0");
    assert_eq!(a.ui(&["key", "F10"])["ok"], true);
    let theme = a.setup_step("border.square");
    assert_eq!(
        setup_option(&theme, "border.square").unwrap()["selected"],
        true
    );
    assert_eq!(
        setup_option(&theme, "theme.night").unwrap()["selected"],
        true
    );
    assert_eq!(a.ui(&["key", "F10"])["ok"], true);
    let icons = a.setup_step("icons.ascii");
    let motion = setup_option(&icons, "motion.reduced").unwrap();
    assert_eq!(motion["selected"], true);
    assert_eq!(motion["enabled"], false);
    assert_eq!(
        setup_option(&icons, "icons.image").unwrap()["enabled"],
        false
    );
    assert_eq!(
        setup_option(&icons, "icons.ascii").unwrap()["selected"],
        true
    );

    let session = a.home()["session"].clone();
    assert_ne!(session, b.home()["session"]);
    let profiles: Value =
        serde_json::from_slice(&fs::read(a.root.join("state/profiles.v1.json")).unwrap()).unwrap();
    assert_eq!(
        profiles["profiles"][a.name.as_str()]["appearance"]["motion_preference"],
        "full"
    );
    a.open("Explorer", false);
    let explorer = a.until("Explorer", |f| f["page"] == "Explorer");
    let close = explorer["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| {
            n["actionable"] == true
                && n["id"]
                    .as_str()
                    .is_some_and(|id| id.contains("workspace.close."))
        })
        .unwrap();
    a.ui(&["click", "--id", close["id"].as_str().unwrap()]);
    a.until("Home", |f| f["page"] == "Home");
    a.open("Launcher", false);
    a.until("Launcher", |f| f["page"] == "Launcher");
    a.open("Command Line", true);
    a.until("Command Line", |f| f["page"] == "CommandLine");
    a.ui(&["text", "/config get language"]);
    a.ui(&["key", "Enter"]);
    a.until("inherited setting", |f| {
        f["lines"].to_string().contains("Set by launch options")
    });
    a.ui(&["text", "exit"]);
    a.ui(&["key", "Enter"]);
    a.until("closed command line", |f| {
        !f.is_null() && f["page"] != "CommandLine"
    });
    a.ui(&["click", "--id", "chrome/shell.power"]);
    a.until("restart menu", |f| {
        f["nodes"].as_array().is_some_and(|ns| {
            ns.iter().any(|n| {
                n["id"]
                    .as_str()
                    .is_some_and(|id| id.starts_with("modal/") && id.ends_with("restart"))
            })
        })
    });
    a.ui(&["key", "r"]);
    a.until("restarted shell", |f| {
        !f["session"].is_null() && f["session"] != session
    });
    a.home();
    let saved_config = fs::read_to_string(&external).unwrap();
    assert_eq!(
        toml::from_str::<toml::Value>(&saved_config).unwrap(),
        toml::from_str::<toml::Value>(external_config).unwrap()
    );
    drop(first);
    let other_profile = b.root.join("state/profiles.v1.json");
    let other_saved = fs::read(&other_profile).unwrap();
    let reset = a.cli(&["--config", external.to_str().unwrap(), "reset"]);
    assert!(
        reset.status.success(),
        "{}",
        String::from_utf8_lossy(&reset.stderr)
    );
    assert_eq!(fs::read(&other_profile).unwrap(), other_saved);
    assert!(external.is_file());
    let _reset = a.start(None);
    a.until("first run after reset", |f| f["page"] == "FirstRunSetup");
}

#[test]
fn standalone_commands_report_bad_inputs_and_preserve_external_directory_permissions() {
    let user = User::new("standalone");
    fs::create_dir_all(&user.root).unwrap();
    let config = user.root.join("external.toml");
    let path = config.to_str().unwrap();
    let shell = Path::new(CLI);
    for invalid in [
        None,
        Some("invalid toml"),
        Some("schema_version = 99"),
        Some("schema_version = 3\n[top_bar]\nshow_time = 'wrong'"),
    ] {
        if let Some(text) = invalid {
            fs::write(&config, text).unwrap();
        }
        let out = user.cli(&["--config", path]);
        assert!(!out.status.success());
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("external.toml"),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(fs::read_to_string(&config).ok().as_deref(), invalid);
    }
    fs::write(&config, "schema_version = 3\n").unwrap();
    #[cfg(windows)]
    let acl = || {
        let result = Command::new("icacls.exe").arg(&user.root).output().unwrap();
        assert!(result.status.success());
        result.stdout
    };
    #[cfg(windows)]
    let before = acl();
    let out = user.cli(&[
        "--config",
        path,
        "config",
        "set",
        "top_bar.show_time",
        "false",
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    #[cfg(windows)]
    assert_eq!(acl(), before);
    let saved = fs::read_to_string(&config).unwrap();
    assert!(saved.contains("show_time = false"));
    let out = user.cli(&["--config", path, "--set", "top_bar.show_time=maybe"]);
    assert!(!out.status.success());
    assert_eq!(fs::read_to_string(&config).unwrap(), saved);
    let own = user.cli(&["config", "get", "top_bar.show_time"]);
    assert!(own.status.success());
    assert!(String::from_utf8_lossy(&own.stdout).contains("= true"));
    fs::write(&config, "schema_version = 3\nlanguage = 'zh-CN'\n").unwrap();
    let help = user.cli(&["--config", path, "config", "--help"]);
    assert!(String::from_utf8_lossy(&help.stdout).contains("字段"));
    let help = Command::new(&shell)
        .args(["--set", "language=zh-CN", "--help"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&help.stdout).contains("选择独立的用户数据"));
    let nested = user.root.join("state/custom");
    fs::create_dir_all(&nested).unwrap();
    let kept = nested.join("keep.toml");
    fs::copy(&config, &kept).unwrap();
    fs::write(nested.join("old.txt"), "reset me").unwrap();
    let reset = user.cli(&["--config", kept.to_str().unwrap(), "reset"]);
    assert!(
        reset.status.success(),
        "{}",
        String::from_utf8_lossy(&reset.stderr)
    );
    assert_eq!(fs::read(&kept).unwrap(), fs::read(&config).unwrap());
    assert!(!nested.join("old.txt").exists());
}
