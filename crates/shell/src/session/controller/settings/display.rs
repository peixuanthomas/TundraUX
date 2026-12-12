use crate::session::*;
use platform::ManagedCommand;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Mode {
    width: u16,
    height: u16,
    millihertz: Option<u32>,
}

impl Mode {
    fn parse(line: &str) -> Option<Self> {
        let (size, rest) = line.trim().split_once(" px")?;
        let (width, height) = size.split_once('x')?;
        let width = width.parse().ok()?;
        let height = height.parse().ok()?;
        if width == 0 || height == 0 {
            return None;
        }
        // wlr-randr prints six decimals but compares modes in integer millihertz.
        let millihertz = if let Some(rate) = rest.strip_prefix(", ") {
            let hz = rate.split_once(" Hz")?.0.parse::<f64>().ok()?;
            if !hz.is_finite() || hz <= 0.0 {
                return None;
            }
            Some((hz * 1000.0).round() as u32)
        } else {
            None
        };
        Some(Self {
            width,
            height,
            millihertz,
        })
    }

    fn argument(&self) -> String {
        let size = format!("{}x{}", self.width, self.height);
        match self.millihertz {
            Some(rate) => format!("{size}@{}Hz", f64::from(rate) / 1000.0),
            None => size,
        }
    }

    fn label(&self) -> String {
        let size = format!("{}×{}", self.width, self.height);
        match self.millihertz {
            Some(rate) => i18n::tr!(
                "settings-display-hz",
                size = size,
                hz = (f64::from(rate) / 1000.0).to_string()
            ),
            None => size,
        }
    }

    fn session_scale(&self, [width, height]: [u16; 2]) -> String {
        // Leave one cell for padding until foot can choose a smaller font at sign-in.
        let x =
            f64::from(self.width) / f64::from(width) / f64::from(ui::MIN_SHELL_TERMINAL_WIDTH + 1);
        let y = f64::from(self.height)
            / f64::from(height)
            / f64::from(ui::MIN_SHELL_TERMINAL_HEIGHT + 1);
        ((x.min(y).min(1.0) * 100.0).floor() / 100.0).to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Screen {
    output: String,
    modes: Vec<Mode>,
    current: usize,
}

impl Screen {
    fn parse(text: &str) -> Option<Self> {
        let mut output = String::new();
        let mut modes = Vec::new();
        let mut current = None;
        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            if !line.starts_with(char::is_whitespace) {
                if current.is_some() {
                    break;
                }
                output = line.split_whitespace().next()?.to_owned();
                modes.clear();
            } else if !output.is_empty()
                && let Some(mode) = Mode::parse(line)
            {
                let index = modes.iter().position(|m| m == &mode).unwrap_or_else(|| {
                    modes.push(mode);
                    modes.len() - 1
                });
                if line.contains("current") {
                    current = Some(index);
                }
            }
        }
        Some(Self {
            output,
            modes,
            current: current?,
        })
    }
}

fn randr(args: &[&str]) -> Option<String> {
    let result = Command::new("/usr/bin/timeout")
        .args(["3", "/usr/bin/wlr-randr"])
        .args(args)
        .env("LC_ALL", "C")
        .output_managed()
        .ok()?;
    result
        .status
        .success()
        .then(|| String::from_utf8_lossy(&result.stdout).into_owned())
}

fn configure(
    path: &Path,
    selection: Option<(String, Mode)>,
    cell: [u16; 2],
    run: impl Fn(&[&str]) -> Option<String>,
) -> Result<Screen, &'static str> {
    let query = || {
        run(&[])
            .and_then(|text| Screen::parse(&text))
            .ok_or("settings-display-unavailable")
    };
    let mut screen = query()?;
    if let Some((output, mode)) = selection {
        if screen.output != output || !screen.modes.contains(&mode) {
            return Err("settings-display-changed");
        }
        let argument = mode.argument();
        if mode != screen.modes[screen.current] {
            let scale = mode.session_scale(cell);
            run(&["--output", &output, "--mode", &argument, "--scale", &scale])
                .ok_or("settings-display-failed")?;
            screen = query()?;
            if screen.output != output || screen.modes[screen.current] != mode {
                return Err("settings-display-failed");
            }
        }
        platform::atomic_write_document(path, format!("{output} {argument}\n").as_bytes())
            .map_err(|_| "settings-display-save-failed")?;
    }
    Ok(screen)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::session) struct DisplaySettings {
    busy: bool,
    screen: Option<Screen>,
}

impl DisplaySettings {
    pub(super) fn card(&self) -> ui::SettingsCardViewModel {
        use ui::{
            SettingsControlKind as Kind, SettingsField as Field, SettingsItemViewModel as Item,
        };
        let screen = self.screen.as_ref();
        let mut items = vec![
            Item::new(
                Field::DisplayMode,
                i18n::tr!("settings-display-mode"),
                screen
                    .map(|s| s.modes[s.current].label())
                    .unwrap_or_else(|| i18n::tr!("settings-device-not-obtained")),
                i18n::tr!("settings-display-help"),
                Kind::Picker,
            )
            .enabled(!self.busy && screen.is_some()),
        ];
        if let Some(screen) = screen {
            items.push(Item::new(
                Field::DisplayDevice,
                i18n::tr!("settings-device-display-device"),
                &screen.output,
                "",
                Kind::ReadOnly,
            ));
        }
        ui::SettingsCardViewModel::new(i18n::tr!("ui-settings-display"), items)
    }
}

impl ShellSession {
    pub(super) fn refresh_display(&mut self) {
        self.run_display_job(None);
    }

    pub(super) fn display_mode_options(&self) -> Option<Vec<(String, String)>> {
        let display = self.pages.settings.display.as_ref()?;
        let screen = display.screen.as_ref().filter(|_| !display.busy)?;
        let mut options: Vec<_> = screen
            .modes
            .iter()
            .map(|m| (m.label(), String::new()))
            .collect();
        options[screen.current].1 = i18n::tr!("settings-display-current");
        Some(options)
    }

    pub(super) fn current_display_mode_index(&self) -> usize {
        self.pages
            .settings
            .display
            .as_ref()
            .and_then(|d| d.screen.as_ref())
            .map_or(0, |s| s.current)
    }

    pub(super) fn apply_display_mode(&mut self, index: usize) {
        let Some(screen) = self
            .pages
            .settings
            .display
            .as_ref()
            .and_then(|d| d.screen.as_ref())
        else {
            return;
        };
        let Some(mode) = screen.modes.get(index) else {
            return;
        };
        let selection = (screen.output.clone(), mode.clone());
        if let Some(state) = self.pages.settings.settings_state.as_mut() {
            state.picker = None;
        }
        self.run_display_job(Some(selection));
    }

    fn run_display_job(&mut self, selection: Option<(String, Mode)>) {
        let Some(display) = self.pages.settings.display.as_mut().filter(|d| !d.busy) else {
            return;
        };
        display.busy = true;
        if let Some(state) = self.pages.settings.settings_state.as_mut() {
            state.status = i18n::msg!("settings-working").into();
        }
        let cell = self.terminal_image_cell_size;
        let saving = selection.is_some();
        let work = move || {
            let home = std::env::var_os("XDG_CONFIG_HOME").ok_or("settings-display-unavailable")?;
            configure(
                &Path::new(&home).join("TundraUX/display-mode"),
                selection,
                cell,
                randr,
            )
        };
        let complete = move |session: &mut Self, result| session.finish_display_job(result, saving);
        if self
            .submit_workspace_job(work, Result::is_ok, complete)
            .is_err()
        {
            self.finish_display_job(Err("management-worker-unavailable"), saving);
        }
    }

    fn finish_display_job(&mut self, result: Result<Screen, &'static str>, saving: bool) {
        let Some(display) = self.pages.settings.display.as_mut() else {
            return;
        };
        display.busy = false;
        let status = match result {
            Ok(screen) => {
                display.screen = Some(screen);
                if saving {
                    "settings-display-saved"
                } else {
                    "settings-display-help"
                }
            }
            Err(message) => {
                display.screen = None;
                message
            }
        };
        if let Some(state) = self.pages.settings.settings_state.as_mut()
            && state.category == ui::SettingsCategory::Display
        {
            state.status = i18n::msg!(status).into();
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/session/controller/settings/display_tests.rs"]
mod tests;
