use std::{
    borrow::Cow,
    io::{IsTerminal, Write},
    sync::{Arc, Mutex},
};

use platform::{SystemCommandSession, SystemCommandShell};
use ratatui::style::Color;
use rustyline::error::ReadlineError;
use rustyline::history::MemHistory;
use rustyline::{
    Cmd, ConditionalEventHandler, Config, Editor, Event, EventContext, EventHandler, Helper,
    KeyCode, KeyEvent, Modifiers, Movement, RepeatCount, completion::Completer,
    highlight::Highlighter, hint::Hinter, validate::Validator,
};

mod completion;
mod path_commands;
use completion::{CommandHint, command_completions, command_hint};
use path_commands::PathCommands;

struct PromptDisplay {
    accent: String,
    embedded: bool,
    path_commands: PathCommands,
    selection: Arc<Mutex<CompletionSelection>>,
}

#[derive(Default)]
struct CompletionSelection {
    line: String,
    pos: usize,
    index: Option<usize>,
}

impl CompletionSelection {
    fn update_context(&mut self, line: &str, pos: usize) {
        if self.line != line || self.pos != pos {
            self.line = line.to_string();
            self.pos = pos;
            self.index = None;
        }
    }
}

struct CompletionKeys(Arc<Mutex<CompletionSelection>>);

const TAB_KEY: KeyEvent = KeyEvent(KeyCode::Tab, Modifiers::NONE);

impl ConditionalEventHandler for CompletionKeys {
    fn handle(
        &self,
        event: &Event,
        count: RepeatCount,
        _positive: bool,
        context: &EventContext<'_>,
    ) -> Option<Cmd> {
        if event.get(0) == Some(&TAB_KEY) || event.get(0) == Some(&KeyEvent::from('\t')) {
            return Some(
                if context.pos() == context.line().len() && context.hint_text().is_some() {
                    Cmd::CompleteHint
                } else {
                    Cmd::Noop
                },
            );
        }
        if context.pos() < context.line().len() {
            return Some(Cmd::Move(Movement::ForwardChar(count)));
        }
        let mut selection = self.0.lock().unwrap();
        selection.update_context(context.line(), context.pos());
        selection.index = Some(selection.index.map_or(0, |index| index + 1));
        Some(Cmd::Repaint)
    }
}

impl PromptDisplay {
    fn new(watchdog: Option<&watchdog::AppWatchdog>, embedded: bool) -> Self {
        Self {
            embedded,
            accent: crate::ansi_foreground(
                inherited_accent().unwrap_or_else(|| ui::ThemeTokens::default().accent),
            ),
            path_commands: PathCommands::new(watchdog),
            selection: Arc::default(),
        }
    }
}

pub(crate) fn inherited_accent() -> Option<Color> {
    std::env::var("TUNDRA_COMMAND_LINE_ACCENT")
        .ok()
        .and_then(|value| validated_foreground(&value))
}

fn validated_foreground(value: &str) -> Option<Color> {
    let parameters = value.strip_prefix("\x1b[")?.strip_suffix('m')?;
    let values = parameters
        .split(';')
        .map(str::parse::<u8>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    match *values.as_slice() {
        [n @ 30..=37] => Some(Color::Indexed(n - 30)),
        [n @ 90..=97] => Some(Color::Indexed(n - 90 + 8)),
        [39] => Some(Color::Reset),
        [38, 5, n] => Some(Color::Indexed(n)),
        [38, 2, r, g, b] => Some(Color::Rgb(r, g, b)),
        _ => None,
    }
}

impl Completer for PromptDisplay {
    type Candidate = String;
    fn complete(
        &self,
        line: &str,
        pos: usize,
        _context: &rustyline::Context<'_>,
    ) -> rustyline::Result<(usize, Vec<String>)> {
        Ok(command_completions(
            line,
            pos,
            &self.path_commands.commands(),
            self.embedded,
        ))
    }
}
impl Hinter for PromptDisplay {
    type Hint = CommandHint;
    fn hint(
        &self,
        line: &str,
        pos: usize,
        _context: &rustyline::Context<'_>,
    ) -> Option<CommandHint> {
        let mut selection = self.selection.lock().unwrap();
        selection.update_context(line, pos);
        command_hint(
            line,
            pos,
            &self.path_commands.commands(),
            selection.index,
            self.embedded,
        )
    }
}
impl Validator for PromptDisplay {}
impl Helper for PromptDisplay {}

impl Highlighter for PromptDisplay {
    fn highlight_hint<'h>(&self, hint: &'h str) -> Cow<'h, str> {
        Cow::Owned(format!("\x1b[90m{hint}\x1b[39m"))
    }

    fn highlight_prompt<'b, 's: 'b, 'p: 'b>(
        &'s self,
        prompt: &'p str,
        default: bool,
    ) -> Cow<'b, str> {
        if default
            && let Some(identity) = prompt
                .strip_prefix("○ ")
                .and_then(|rest| rest.strip_suffix(" >> "))
        {
            // Only decorate the rendered prompt. Windows rustyline counts CSI
            // bytes as visible text when calculating the undecorated layout.
            Cow::Owned(format!(
                "○\x1b[777;0z {}{identity}\x1b[39m >> ",
                self.accent
            ))
        } else {
            Cow::Borrowed(prompt)
        }
    }
}

use crate::cli::lifecycle;
use crate::cli::{CliCommand, CliError, diagnostic, help_text, parse_args};

/// Reserved process status used by the embedded REPL to ask its parent Shell
/// to perform the destructive storage reset and restart itself.
pub const EMBEDDED_RESET_EXIT_CODE: i32 = 75;

/// Private environment contract with the Shell's embedded Command Line host.
pub(crate) const COMMAND_LINE_USERNAME_ENV: &str = "TUNDRA_COMMAND_LINE_USERNAME";
const COMMAND_LINE_STARTUP_HINT_ENV: &str = "TUNDRA_COMMAND_LINE_STARTUP_HINT";
const COMMAND_LINE_SHELL_ENV: &str = "TUNDRA_COMMAND_LINE_SHELL";
pub(crate) const COMMAND_LINE_LANGUAGE_ENV: &str = "TUNDRA_COMMAND_LINE_LANGUAGE";

/// Runs an interactive Tundra command loop. The callback is deliberately the
/// normal CLI dispatcher, so REPL input cannot drift from the regular CLI
/// command surface.
pub(crate) fn run_repl<F>(
    embedded: bool,
    watchdog: Option<&watchdog::AppWatchdog>,
    mut execute_cli: F,
) -> i32
where
    F: FnMut(&[String]) -> i32,
{
    let _language = if embedded {
        let mut language = std::env::var(COMMAND_LINE_LANGUAGE_ENV)
            .ok()
            .and_then(|code| {
                let root = i18n::default_asset_root().ok()?;
                Some(i18n::LanguageSnapshot::load_startup(root, &code, 1).snapshot)
            })
            .unwrap_or_else(|| i18n::LanguageSnapshot::embedded(0));
        language
            .add_application(crate::process_host::registry::Entry::CommandLine.resources())
            .expect("built-in Command Line translations");
        Some(i18n::enter_snapshot(Arc::new(language)))
    } else {
        None
    };
    let config = match Config::builder().history_ignore_dups(true) {
        // Emacs mode otherwise waits indefinitely after Escape and consumes
        // the next ordinary character as an Alt binding (e.g. the e in exit).
        // The embedded host writes complete escape sequences atomically.
        Ok(builder) => builder
            .keyseq_timeout(Some(100))
            .color_mode(if embedded {
                // The helper carries both prompt colors and host status metadata.
                rustyline::ColorMode::Forced
            } else {
                rustyline::ColorMode::Enabled
            })
            .build(),
        Err(error) => {
            eprintln!("ERROR: could not configure command line: {error}");
            return 1;
        }
    };
    let mut editor =
        match Editor::<PromptDisplay, MemHistory>::with_history(config, MemHistory::new()) {
            Ok(editor) => editor,
            Err(error) => {
                eprintln!("ERROR: could not start command line: {error}");
                return 1;
            }
        };
    let helper = PromptDisplay::new(watchdog, embedded);
    editor.bind_sequence(KeyEvent(KeyCode::BackTab, Modifiers::NONE), Cmd::Noop);
    // Windows reports the Tab key separately from Ctrl+I.
    for key in [
        TAB_KEY,
        KeyEvent::from('\t'),
        KeyEvent(KeyCode::Right, Modifiers::NONE),
    ] {
        editor.bind_sequence(
            key,
            EventHandler::Conditional(Box::new(CompletionKeys(Arc::clone(&helper.selection)))),
        );
    }
    editor.set_helper(Some(helper));
    let shell = if embedded {
        std::env::var(COMMAND_LINE_SHELL_ENV)
            .ok()
            .and_then(|program| {
                SystemCommandShell::choices()
                    .iter()
                    .copied()
                    .find(|shell| shell.program() == Some(program.as_str()))
            })
            .unwrap_or_default()
    } else {
        SystemCommandShell::Default
    };
    let mut system_session = None;
    if embedded {
        let hint = std::env::var(COMMAND_LINE_STARTUP_HINT_ENV)
            .ok()
            .filter(|hint| !hint.is_empty() && !hint.chars().any(char::is_control))
            .unwrap_or_else(|| {
                i18n::render_diagnostic(&i18n::msg!("shell-command-line-startup-hint"))
            });
        println!("{hint}");
    } else {
        #[cfg(target_os = "linux")]
        let hint = i18n::tr!("cli-start-linux");
        #[cfg(windows)]
        let hint = i18n::tr!("cli-start-windows");
        #[cfg(not(any(target_os = "linux", windows)))]
        let hint = i18n::tr!("cli-start-unix");
        println!("{hint}");
    }
    let mut separate_next_prompt = false;

    loop {
        if separate_next_prompt {
            println!();
        }
        // Only copy lookup settings here. Never wait for filesystem reads
        // before showing the prompt or handling a key.
        if let Some(helper) = editor.helper_mut()
            && let Some(search) = system_session.as_ref().map_or_else(
                || {
                    SystemCommandSession::new()
                        .ok()
                        .map(|s| s.executable_search_path())
                },
                |s: &SystemCommandSession| Some(s.executable_search_path()),
            )
        {
            helper.path_commands.refresh(search);
        }
        let prompt = repl_prompt(embedded, system_session.as_ref());
        // Keep layout input free of terminal controls on every platform.
        // PromptDisplay adds colors and marker metadata only during rendering.
        let prompt = if embedded {
            format!("○ {prompt}")
        } else {
            prompt
        };
        let line = match editor.readline(&prompt) {
            Ok(line) => line,
            Err(ReadlineError::Interrupted) => {
                report_command_status(embedded, 1);
                separate_next_prompt = true;
                continue;
            }
            Err(ReadlineError::Eof) => return 0,
            Err(error) => {
                eprintln!("ERROR: command line input failed: {error}");
                return 1;
            }
        };
        let line = line.trim_start();
        separate_next_prompt = true;
        if is_exit_line(&line) {
            report_command_status(embedded, 0);
            return 0;
        }
        if !line.is_empty() {
            let _ = editor.add_history_entry(line);
        }

        let Some(ux_command) = ux_command_input(line) else {
            let code = run_system_command(&mut system_session, shell, line, embedded);
            if code != 0 && !is_system_help(line) && is_likely_ux_command(line) {
                eprintln!(
                    "{}",
                    i18n::tr!("cli-ux-command", command = visible_command(line))
                );
            }
            report_command_status(embedded, code);
            continue;
        };
        let mut lexer = shlex::Shlex::new(ux_command);
        let mut arguments = lexer.by_ref().collect::<Vec<_>>();
        if lexer.had_error {
            eprintln!(
                "{}",
                diagnostic::describe(&arguments, &CliError::InvalidSyntax, "/")
            );
            report_command_status(embedded, 2);
            continue;
        }

        if embedded && let Some(code) = super::open::run(&arguments) {
            report_command_status(embedded, code);
            continue;
        }

        if embedded
            && let Some(command) = lifecycle::parse(
                &arguments,
                system_session.as_ref().map(|session| session.current_dir()),
            )
        {
            let code = match command {
                Ok(lifecycle::Command::Help(message)) => {
                    println!("{message}");
                    0
                }
                Ok(lifecycle::Command::Request(request, delay)) => {
                    if let Some(path) = lifecycle::request_path() {
                        match lifecycle::send(&path, &request, delay) {
                            Ok(()) => return lifecycle::EXIT_CODE as i32,
                            Err(error) => eprintln!(
                                "{}",
                                i18n::tr!(
                                    "shell-lifecycle-request-failed",
                                    reason = error.to_string()
                                )
                            ),
                        }
                    } else {
                        eprintln!("{}", i18n::tr!("shell-lifecycle-unavailable"));
                    }
                    1
                }
                Err(error) => {
                    eprintln!("{error}");
                    2
                }
            };
            report_command_status(embedded, code);
            continue;
        }

        let parsed = parse_args(&arguments);
        if let Ok(command) = &parsed
            && let Some(topic) = command.help_topic()
        {
            println!("{}", help_text::render(topic, "/"));
            if topic.is_empty() && embedded {
                println!("{}", lifecycle::overview());
            }
            report_command_status(embedded, 0);
            continue;
        }

        if matches!(
            parsed,
            Ok(CliCommand::Launcher(crate::cli::LauncherAction::Pin(_)))
        ) {
            if let Some(session) = system_session.as_ref() {
                let path = std::path::Path::new(&arguments[2]);
                if path.is_relative() {
                    arguments[2] = session
                        .current_dir()
                        .join(path)
                        .to_string_lossy()
                        .into_owned();
                }
            }
        }

        let code = match parsed {
            Ok(CliCommand::ScreenKeyboard) if embedded => {
                eprintln!("{}", i18n::tr!("cli-external-keyboard"));
                1
            }
            Ok(CliCommand::TestWatchdogPanic) if embedded => {
                println!("Triggering a real Shell panic; the current session will be discarded.");
                return crate::COMMAND_LINE_PANIC_EXIT_CODE as i32;
            }
            Ok(CliCommand::Repl { .. }) => {
                eprintln!(
                    "{}",
                    diagnostic::marked(&arguments, 0, "/", &i18n::tr!("cli-nested-repl"))
                );
                1
            }
            Ok(CliCommand::Reset) => {
                if confirm_reset(&mut editor) {
                    if embedded {
                        println!("{}", i18n::tr!("startup-brand-reset-requested"));
                        return EMBEDDED_RESET_EXIT_CODE;
                    }
                    execute_cli(&arguments)
                } else {
                    println!("{}", i18n::tr!("startup-brand-reset-cancelled"));
                    1
                }
            }
            Ok(_) => execute_cli(&arguments),
            Err(error) => {
                eprintln!("{}", diagnostic::describe(&arguments, &error, "/"));
                let likely_system_command =
                    matches!(error, crate::cli::CliError::UnknownCommand(_))
                        && system_session
                            .as_ref()
                            .map(|session| session.is_likely_command(&arguments[0]))
                            .unwrap_or_else(|| {
                                SystemCommandSession::new()
                                    .is_ok_and(|session| session.is_likely_command(&arguments[0]))
                            });
                if likely_system_command {
                    eprintln!(
                        "{}",
                        i18n::tr!("cli-system-command", command = visible_command(ux_command))
                    );
                }
                2
            }
        };
        report_command_status(embedded, code);
    }
}

fn ux_command_input(line: &str) -> Option<&str> {
    if line.is_empty() {
        return Some("");
    }
    let command = line.strip_prefix('/')?;
    let name = command.split_whitespace().next().unwrap_or_default();
    // An absolute executable path such as /usr/bin/ls is ordinary system
    // input. A single leading slash such as /help selects a UX command.
    (!name.contains('/')).then_some(command)
}

fn is_system_help(line: &str) -> bool {
    line.split_whitespace().next() == Some("help")
}

fn is_likely_ux_command(line: &str) -> bool {
    shlex::split(line).is_some_and(|arguments| {
        !arguments.is_empty()
            && !matches!(
                parse_args(arguments),
                Err(crate::cli::CliError::UnknownCommand(_))
            )
    })
}

pub(super) fn visible_command(command: &str) -> String {
    let mut visible = String::new();
    for character in command.chars() {
        if character.is_control() {
            visible.extend(character.escape_default());
        } else {
            visible.push(character);
        }
    }
    visible
}

/// Only the embedded terminal interprets this private, bounded CSI protocol.
fn report_command_status(embedded: bool, code: i32) {
    if embedded {
        print!("\x1b[777;1;{}z", u8::from(code != 0));
        let _ = std::io::stdout().flush();
    }
}

fn repl_prompt(embedded: bool, system_session: Option<&SystemCommandSession>) -> String {
    let username = if embedded {
        std::env::var(COMMAND_LINE_USERNAME_ENV).ok()
    } else {
        standalone_username()
    };
    let directory = system_session
        .map(|session| session.current_dir().to_path_buf())
        .or_else(|| std::env::current_dir().ok());
    prompt_for_username(username.as_deref(), directory.as_deref())
}

fn standalone_username() -> Option<String> {
    ["USERNAME", "USER"]
        .into_iter()
        .find_map(|name| std::env::var(name).ok())
}

fn prompt_for_username(username: Option<&str>, directory: Option<&std::path::Path>) -> String {
    let username = username
        .map(str::trim)
        .filter(|username| is_safe_prompt_username(username))
        .unwrap_or("tundra");
    let mut path = String::new();
    if let Some(directory) = directory {
        for character in directory.to_string_lossy().chars() {
            // Filenames can contain terminal controls or line breaks. Display
            // those visibly without letting them move the cursor or hide text.
            if character.is_control() {
                path.extend(character.escape_default());
            } else {
                path.push(character);
            }
        }
    } else {
        path.push('?');
    }
    format!("{username}@{path} >> ")
}

fn is_safe_prompt_username(username: &str) -> bool {
    !username.is_empty()
        && username.len() <= 64
        && username.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
        })
}

fn confirm_reset(editor: &mut Editor<PromptDisplay, MemHistory>) -> bool {
    let mut prompt = i18n::tr!("startup-brand-reset-prompt");
    // Rustyline can skip prompts on piped input, depending on TERM.
    if !std::io::stdin().is_terminal() {
        let mut out = std::io::stdout().lock();
        if write!(out, "{prompt}").and_then(|_| out.flush()).is_err() {
            return false;
        }
        prompt.clear();
    }
    match editor.readline(&prompt) {
        Ok(answer) => is_reset_confirmation(&answer),
        Err(ReadlineError::Interrupted | ReadlineError::Eof) => false,
        Err(error) => {
            eprintln!("ERROR: command line input failed: {error}");
            false
        }
    }
}

fn is_exit_line(line: &str) -> bool {
    line == "exit"
}

fn is_reset_confirmation(answer: &str) -> bool {
    answer == "RESET"
}

/// Executes system input unchanged and returns the operating
/// system command's status. The REPL intentionally remains open afterwards.
fn run_system_command(
    session: &mut Option<SystemCommandSession>,
    shell: SystemCommandShell,
    command: &str,
    embedded: bool,
) -> i32 {
    if command.trim().is_empty() {
        eprintln!("ERROR: an operating-system command is required");
        return 2;
    }

    let result = (|| {
        if session.is_none() {
            *session = Some(SystemCommandSession::with_shell(shell)?);
        }
        session
            .as_mut()
            .expect("initialized system session")
            .run(command)
    })();
    match result {
        Ok(result) => {
            let exit_code = result.exit_code;
            if embedded {
                println!("\x1b[90m[system exit code: {exit_code}]\x1b[39m");
            } else {
                println!("[system exit code: {exit_code}]");
            }
            if let Some(error) = result.state_error {
                eprintln!(
                    "WARNING: could not retain command state; the next system command will use the last saved environment and directory: {error}"
                );
            }
            exit_code
        }
        Err(error) => {
            eprintln!("ERROR: could not run operating-system command: {error}");
            1
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/repl/tests.rs"]
mod tests;
