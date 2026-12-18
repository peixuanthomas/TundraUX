use std::{
    io::{self, IsTerminal, Write},
    time::Instant,
};

use crossterm::{cursor, event, execute, style::ResetColor, terminal};
use ratatui::style::Color;
use ui::components::{RainbowText, RollText};

use crate::{
    ansi_foreground,
    cli::{self, TextEffect, config_command},
    startup, terminal_session,
};

pub(crate) fn run(
    platform: &dyn platform::Platform,
    output: &mut impl Write,
    effect: TextEffect,
    text: &str,
) -> io::Result<()> {
    if !io::stdout().is_terminal() || !io::stdin().is_terminal() {
        return writeln!(output, "{text}");
    }
    let mut raw = terminal_session::TemporaryRawMode::enter().map_err(io::Error::other)?;
    execute!(output, cursor::Hide)?;
    let result = match effect {
        TextEffect::Roll(color) => roll(output, text, roll_color(platform, color)),
        TextEffect::Rainbow => rainbow(output, text),
    };
    let restore = execute!(
        output,
        ResetColor,
        cursor::Show,
        crossterm::style::Print("\r\n")
    );
    result.and(restore).and(raw.restore())
}

fn roll_color(platform: &dyn platform::Platform, color: Option<storage::AccentColor>) -> Color {
    let capabilities = terminal_session::text_render_capabilities();
    if let Some(color) = color {
        let color = startup::ui_theme_color(color);
        return if capabilities.color == ui::ColorCapability::Ansi {
            capabilities.terminal_colors.nearest_ansi(color)
        } else {
            color
        };
    }

    // Settings can change after the host supplied the prompt color.
    let storage = config_command::config_storage(platform).ok();
    let user = std::env::var(cli::COMMAND_LINE_USERNAME_ENV).ok();
    let profile = storage.as_ref().and_then(|storage| {
        config_command::profile_appearance(platform, storage, user)
            .ok()
            .flatten()
    });
    if profile.is_none()
        && let Some(accent) = cli::inherited_accent()
    {
        return accent;
    }
    let appearance = profile.unwrap_or_else(|| {
        storage
            .and_then(|storage| storage.load_config().ok())
            .or_else(|| crate::launch_args::launch_defaults().ok())
            .unwrap_or_default()
            .appearance
    });
    let mode = if appearance.color_mode == storage::ColorMode::Classic {
        ui::ColorCapability::Ansi
    } else {
        capabilities.color
    };
    startup::appearance_theme(&appearance)
        .tokens()
        .for_capability(mode)
        .accent
}

fn roll(output: &mut impl Write, text: &str, color: Color) -> io::Result<()> {
    let mut animation = RollText::new(text);
    animation.color = color;
    write!(output, "{}", ansi_foreground(animation.color))?;
    let start = Instant::now();
    while start.elapsed() < animation.duration() {
        let elapsed = start.elapsed();
        let width = usize::from(terminal::size()?.0);
        // Only the final output may wrap into the next terminal row.
        write!(output, "\r{:.width$}", animation.frame(elapsed).to_string())?;
        output.flush()?;
        let next = elapsed.as_millis() / RollText::FRAME_INTERVAL.as_millis() + 1;
        let delay = (RollText::FRAME_INTERVAL * next as u32).saturating_sub(start.elapsed());
        if event::poll(delay)?
            && let Some(key) = event::read()?.as_key_press_event()
            && key.modifiers == event::KeyModifiers::CONTROL
            && matches!(key.code, event::KeyCode::Char('c' | 'C'))
        {
            break;
        }
    }
    write!(output, "\r{text}")
}

fn rainbow(output: &mut impl Write, text: &str) -> io::Result<()> {
    let capabilities = terminal_session::text_render_capabilities();
    let start = Instant::now();
    let mut frame = Vec::new();
    let mut exit = false;
    loop {
        let now = Instant::now();
        let elapsed = now.duration_since(start);
        let deadline = now + ui::animation_frame_delay(elapsed);
        let mut width = if exit {
            usize::MAX
        } else {
            usize::from(terminal::size()?.0)
        };
        frame.clear();
        frame.push(b'\r');
        for span in RainbowText::new(text, elapsed)
            .into_text()
            .lines
            .into_iter()
            .flat_map(|line| line.spans)
        {
            let Some(remaining) = width.checked_sub(span.width()) else {
                break;
            };
            width = remaining;
            let mut color = span.style.fg.unwrap_or_default();
            if capabilities.color == ui::ColorCapability::Ansi {
                color = capabilities.terminal_colors.nearest_ansi(color);
            }
            write!(frame, "{}{}", ansi_foreground(color), span.content)?;
        }
        output.write_all(&frame)?;
        output.flush()?;
        if exit {
            return Ok(());
        }
        exit = event::poll(deadline.saturating_duration_since(Instant::now()))?
            && event::read()?.is_key_press();
    }
}
