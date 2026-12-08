//! Terminal visual tokens and the compatibility theme used by existing
//! screens. New components consume [`ThemeTokens`]; the small `TundraTheme`
//! facade keeps older view models source-compatible while they are migrated.

use std::time::Duration;

use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, BorderType};

/// Active UI transitions target 144 FPS; idle frames remain event-driven.
pub const ANIMATION_FRAME_INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 144);

/// Time until the next animation tick on the session clock. Late wakes skip expired ticks.
pub fn animation_frame_delay(elapsed: Duration) -> Duration {
    let phase_ns = elapsed.as_nanos() % ANIMATION_FRAME_INTERVAL.as_nanos();
    ANIMATION_FRAME_INTERVAL - Duration::from_nanos(phase_ns as u64)
}

/// Shared compact spacing for page compositions.
pub struct SpringStyle;
impl SpringStyle {
    pub const CARD_GAP: u16 = 1;
    pub const PAGE_INSET: u16 = 1;
}

/// Terminal colour fidelity detected by the shell.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ColorCapability {
    #[default]
    TrueColor,
    Ansi,
}

/// Rendering features that affect visual choices without changing interaction
/// semantics. More capabilities can be added without changing component APIs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RenderCapabilities {
    pub color: ColorCapability,
    pub image_protocol: bool,
    pub terminal_colors: TerminalColors,
}

/// Host-reported ANSI palette and defaults; missing entries retain fallbacks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TerminalColors {
    pub palette: [Option<[u8; 3]>; 16],
    pub foreground: Option<[u8; 3]>,
    pub background: Option<[u8; 3]>,
}

impl TerminalColors {
    pub const fn unknown() -> Self {
        Self {
            palette: [None; 16],
            foreground: None,
            background: None,
        }
    }

    pub(crate) fn nearest_ansi(self, color: Color) -> Color {
        let Color::Rgb(red, green, blue) = color else {
            return color;
        };
        const COLORS: [Color; 16] = [
            Color::Black,
            Color::Red,
            Color::Green,
            Color::Yellow,
            Color::Blue,
            Color::Magenta,
            Color::Cyan,
            Color::Gray,
            Color::DarkGray,
            Color::LightRed,
            Color::LightGreen,
            Color::LightYellow,
            Color::LightBlue,
            Color::LightMagenta,
            Color::LightCyan,
            Color::White,
        ];
        COLORS
            .into_iter()
            .min_by_key(|candidate| {
                let (r, g, b) = color_rgb(self.resolve(*candidate, false)).unwrap();
                (i32::from(red) - i32::from(r)).pow(2)
                    + (i32::from(green) - i32::from(g)).pow(2)
                    + (i32::from(blue) - i32::from(b)).pow(2)
            })
            .unwrap()
    }

    /// Formats a display color using the terminal's palette when available.
    pub fn color_code(self, color: Color, foreground: bool) -> String {
        let resolved = self.resolve(color, foreground);
        match color_rgb(resolved) {
            Some((r, g, b)) => format!("#{r:02X}{g:02X}{b:02X}"),
            None => resolved.to_string(),
        }
    }

    fn resolve(self, color: Color, foreground: bool) -> Color {
        let index = match color {
            Color::Reset => {
                return (if foreground {
                    self.foreground
                } else {
                    self.background
                })
                .map_or(color, |[r, g, b]| Color::Rgb(r, g, b));
            }
            Color::Indexed(index @ 0..=15) => index,
            Color::Black => 0,
            Color::Red => 1,
            Color::Green => 2,
            Color::Yellow => 3,
            Color::Blue => 4,
            Color::Magenta => 5,
            Color::Cyan => 6,
            Color::Gray => 7,
            Color::DarkGray => 8,
            Color::LightRed => 9,
            Color::LightGreen => 10,
            Color::LightYellow => 11,
            Color::LightBlue => 12,
            Color::LightMagenta => 13,
            Color::LightCyan => 14,
            Color::White => 15,
            _ => return color,
        };
        self.palette[usize::from(index)].map_or(color, |[r, g, b]| Color::Rgb(r, g, b))
    }
}

impl RenderCapabilities {
    pub const fn ansi() -> Self {
        Self {
            color: ColorCapability::Ansi,
            image_protocol: false,
            terminal_colors: TerminalColors::unknown(),
        }
    }
}

/// Complete terminal colour vocabulary.
///
/// The names are semantic rather than widget-specific, allowing a screen to
/// state intent without inventing another local palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeTokens {
    pub border_shape: BorderShape,
    pub canvas: Color,
    pub editor_canvas: Color,
    pub surface: Color,
    pub raised: Color,
    pub border: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub accent_soft: Color,
    pub accent_strong: Color,
    pub focus: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
    pub shadow: Color,
}

impl ThemeTokens {
    pub fn editor_media_colors(&self) -> ([u8; 3], [u8; 3]) {
        let foreground = color_rgb(self.text).unwrap_or((255, 255, 255));
        let background = color_rgb(self.editor_canvas).unwrap_or((0, 0, 0));
        (foreground.into(), background.into())
    }

    /// Text over a solid fill uses whichever of black and white has the higher
    /// sRGB contrast ratio. ANSI colours use the conventional xterm palette;
    /// terminals can override that palette. `Reset` has no known RGB value, so
    /// retain the theme's ordinary text colour for the terminal default.
    pub fn filled_style(&self, background: Color) -> Style {
        Style::default()
            .fg(contrast_text(background).unwrap_or(self.text))
            .bg(background)
    }

    /// The Tundra base palette.
    pub const fn glacier_night() -> Self {
        Self {
            border_shape: BorderShape::Rounded,
            canvas: Color::Rgb(0x07, 0x11, 0x16),
            editor_canvas: Color::Black,
            surface: Color::Rgb(0x0D, 0x1B, 0x22),
            raised: Color::Rgb(0x13, 0x26, 0x2F),
            border: Color::Rgb(0x29, 0x43, 0x4E),
            text: Color::Rgb(0xE6, 0xF1, 0xF4),
            muted: Color::Rgb(0x8E, 0xA7, 0xB0),
            accent: Color::Rgb(0x63, 0xD3, 0xE5),
            accent_soft: Color::Rgb(0x15, 0x3B, 0x46),
            accent_strong: Color::Rgb(0x76, 0xE1, 0xF1),
            focus: Color::Rgb(0xA4, 0xF1, 0xFA),
            success: Color::Rgb(0x79, 0xD6, 0x9B),
            warning: Color::Rgb(0xEB, 0xCB, 0x78),
            danger: Color::Rgb(0xF2, 0x7D, 0x89),
            shadow: Color::Rgb(0x02, 0x06, 0x08),
        }
    }

    /// Applies a user accent while deriving its dependent roles. The neutral
    /// surface colours remain fixed, so a preference cannot turn ordinary
    /// cards into large accent-coloured fields.
    pub fn with_accent(mut self, accent: Color) -> Self {
        if self.accent == accent {
            return self;
        }
        self.accent = accent;
        self.accent_soft = mix(accent, self.surface, 30);
        self.accent_strong = lighten(accent, 18);
        self.focus = lighten(accent, 42);
        self
    }

    pub fn control_background(&self) -> Color {
        match self.raised {
            Color::Rgb(..) => lighten(self.raised, 5),
            _ => self.raised,
        }
    }

    pub fn selected_row_background(&self) -> Color {
        match self.raised {
            Color::Rgb(..) => lighten(self.raised, 8),
            _ => self.canvas,
        }
    }

    pub(crate) fn interaction_background(&self, base: Color, pressed: bool) -> Color {
        match base {
            Color::Rgb(..) => lighten(base, if pressed { 10 } else { 5 }),
            _ if pressed => self.accent,
            _ => base,
        }
    }

    /// Classic colors use a fixed palette regardless of the saved appearance.
    pub fn for_capability(self, capability: ColorCapability) -> Self {
        if capability == ColorCapability::TrueColor {
            return self;
        }

        Self {
            border_shape: self.border_shape,
            canvas: Color::Black,
            editor_canvas: Color::Black,
            surface: Color::Black,
            raised: Color::Black,
            border: Color::White,
            text: Color::White,
            muted: Color::Gray,
            accent: Color::Green,
            accent_soft: Color::Black,
            accent_strong: Color::LightGreen,
            focus: Color::LightGreen,
            success: Color::Green,
            warning: Color::Yellow,
            danger: Color::LightRed,
            shadow: Color::Black,
        }
    }
}

impl Default for ThemeTokens {
    fn default() -> Self {
        Self::glacier_night()
    }
}

/// A per-frame description for terminal animation. `now` is supplied by the
/// host, which makes transition tests deterministic and avoids hidden clocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotionFrame {
    pub now: Duration,
    pub delta: Duration,
    pub reduced_motion: bool,
    /// Playback rate as a percentage. `100` is the design-time duration,
    /// while `200` plays the same motion twice as fast.
    pub animation_speed_percent: u16,
}

impl Default for MotionFrame {
    fn default() -> Self {
        Self {
            now: Duration::ZERO,
            delta: Duration::ZERO,
            reduced_motion: false,
            animation_speed_percent: 100,
        }
    }
}

impl MotionFrame {
    pub const fn reduced(now: Duration) -> Self {
        Self {
            now,
            delta: Duration::ZERO,
            reduced_motion: true,
            animation_speed_percent: 100,
        }
    }

    pub fn scaled_delta(self) -> Duration {
        if self.reduced_motion {
            Duration::ZERO
        } else {
            self.delta
                .mul_f64(f64::from(self.animation_speed_percent.max(1)) / 100.0)
        }
    }
}

/// Fixed Frost Motion durations. A reduced frame resolves every duration to
/// zero while retaining the caller's ordinary event-driven renders.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MotionTimings;

impl MotionTimings {
    pub const FOCUS: Duration = Duration::from_millis(120);
    pub const POPOVER: Duration = Duration::from_millis(120);
    pub const DIALOG: Duration = Duration::from_millis(180);
    pub const PAGE: Duration = Duration::from_millis(160);
    pub const TOAST_ENTER: Duration = Duration::from_millis(200);
    pub const TOAST_EXIT: Duration = Duration::from_millis(150);

    pub fn resolve(frame: MotionFrame, duration: Duration) -> Duration {
        if frame.reduced_motion {
            Duration::ZERO
        } else {
            duration.mul_f64(100.0 / f64::from(frame.animation_speed_percent.max(1)))
        }
    }
}

/// A small transition tracker for hosts that request redraws. It reports an
/// active transition only until its deadline; callers therefore schedule at
/// most 144 FPS while active and do not keep an idle timer alive.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrostMotion {
    started_at: Option<Duration>,
    duration: Duration,
    phases: crate::MotionPhases,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionOverlayKind {
    Dialog,
    Popover,
    Toast,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotionOverlayIdentity<'a> {
    pub kind: MotionOverlayKind,
    pub id: &'a str,
}

/// Stable identities observed by the shell around a state change. Overlay
/// identities retain their semantic type so a popover never inherits dialog
/// timing merely because both happen to be overlays.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MotionIdentity<'a> {
    pub screen: Option<&'a str>,
    pub focus: Option<&'a str>,
    pub overlay: Option<MotionOverlayIdentity<'a>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionTransitionKind {
    Page,
    Focus,
    Dialog,
    Popover,
    Toast,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionDirection {
    Entering,
    Exiting,
    Replacing,
}

/// A render-ready transition. `progress` is the visible amount in thousandths:
/// entering/replacing transitions advance from 0 to 1000 and exits recede from
/// 1000 to 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotionTransition {
    pub kind: MotionTransitionKind,
    pub direction: MotionDirection,
    pub progress: u16,
    /// Progress through this transition's own interval, independent of the
    /// visible value's start and target range.
    pub phase_progress: u16,
    pub active: bool,
    pub next_redraw_in: Duration,
}

impl MotionTransition {
    pub const fn interaction_ready(self) -> bool {
        true
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MotionTransitions {
    pub screen: Option<MotionTransition>,
    pub focus: Option<MotionTransition>,
    pub overlay: Option<MotionTransition>,
}

/// Pure redraw decision for one transition interval. The caller owns the
/// change timestamp, so interruption and reversal restart deterministically
/// without a hidden clock.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MotionSchedule {
    pub screen_transition: bool,
    pub focus_transition: bool,
    pub overlay_transition: bool,
    pub active: bool,
    pub next_redraw_in: Duration,
    pub transitions: MotionTransitions,
}

pub fn schedule_motion(
    prior: MotionIdentity<'_>,
    current: MotionIdentity<'_>,
    changed_at: Duration,
    frame: MotionFrame,
) -> MotionSchedule {
    if frame.reduced_motion {
        return MotionSchedule::default();
    }
    let screen = (prior.screen != current.screen).then(|| {
        schedule_motion_range(
            MotionTransitionKind::Page,
            MotionDirection::Replacing,
            0,
            1_000,
            changed_at,
            frame,
        )
    });
    let focus = (prior.focus != current.focus).then(|| {
        schedule_motion_range(
            MotionTransitionKind::Focus,
            MotionDirection::Replacing,
            0,
            1_000,
            changed_at,
            frame,
        )
    });
    let overlay = (prior.overlay != current.overlay).then(|| {
        let (overlay, direction) = match (prior.overlay, current.overlay) {
            (None, Some(current)) => (current, MotionDirection::Entering),
            (Some(prior), None) => (prior, MotionDirection::Exiting),
            (Some(_), Some(current)) => (current, MotionDirection::Replacing),
            (None, None) => unreachable!("unchanged overlays do not schedule motion"),
        };
        schedule_motion_range(
            match overlay.kind {
                MotionOverlayKind::Dialog => MotionTransitionKind::Dialog,
                MotionOverlayKind::Popover => MotionTransitionKind::Popover,
                MotionOverlayKind::Toast => MotionTransitionKind::Toast,
            },
            direction,
            if matches!(direction, MotionDirection::Exiting) {
                1_000
            } else {
                0
            },
            if matches!(direction, MotionDirection::Exiting) {
                0
            } else {
                1_000
            },
            changed_at,
            frame,
        )
    });
    let transitions = MotionTransitions {
        screen,
        focus,
        overlay,
    };
    let screen_transition = screen.is_some_and(|transition| transition.active);
    let focus_transition = focus.is_some_and(|transition| transition.active);
    let overlay_transition = overlay.is_some_and(|transition| transition.active);
    let active = screen_transition || focus_transition || overlay_transition;
    let next_redraw_in = [screen, focus, overlay]
        .into_iter()
        .flatten()
        .filter(|transition| transition.active)
        .map(|transition| transition.next_redraw_in)
        .min()
        .unwrap_or(Duration::ZERO);
    MotionSchedule {
        screen_transition,
        focus_transition,
        overlay_transition,
        active,
        next_redraw_in,
        transitions,
    }
}

pub fn schedule_motion_range(
    kind: MotionTransitionKind,
    direction: MotionDirection,
    start_progress: u16,
    target_progress: u16,
    changed_at: Duration,
    frame: MotionFrame,
) -> MotionTransition {
    if frame.reduced_motion {
        return MotionTransition {
            kind,
            direction,
            progress: target_progress.min(1_000),
            phase_progress: 1_000,
            active: false,
            next_redraw_in: Duration::ZERO,
        };
    }
    let full_duration = MotionTimings::resolve(
        frame,
        match (kind, direction) {
            (MotionTransitionKind::Page, _) => MotionTimings::PAGE,
            (MotionTransitionKind::Focus, _) => MotionTimings::FOCUS,
            (MotionTransitionKind::Dialog, _) => MotionTimings::DIALOG,
            (MotionTransitionKind::Popover, _) => MotionTimings::POPOVER,
            (MotionTransitionKind::Toast, MotionDirection::Exiting) => MotionTimings::TOAST_EXIT,
            (MotionTransitionKind::Toast, _) => MotionTimings::TOAST_ENTER,
        },
    );
    let distance = start_progress.abs_diff(target_progress);
    let duration = full_duration.mul_f64(f64::from(distance) / 1_000.0);
    let elapsed = frame.now.saturating_sub(changed_at);
    let active = elapsed < duration;
    let normalized = if duration.is_zero() {
        1_000
    } else {
        (elapsed.as_millis().saturating_mul(1_000) / duration.as_millis().max(1)).min(1_000) as u16
    };
    let phase_progress =
        crate::ease_in_out_cruise(normalized).min(if active { 999 } else { 1_000 });
    let progress = interpolate_progress(start_progress, target_progress, phase_progress);
    MotionTransition {
        kind,
        direction,
        progress,
        phase_progress,
        active,
        next_redraw_in: if active {
            duration
                .saturating_sub(elapsed)
                .min(ANIMATION_FRAME_INTERVAL)
        } else {
            Duration::ZERO
        },
    }
}

fn interpolate_progress(start: u16, target: u16, phase: u16) -> u16 {
    let start = i32::from(start.min(1_000));
    let delta = i32::from(target.min(1_000)) - start;
    (start + delta * i32::from(phase.min(1_000)) / 1_000).clamp(0, 1_000) as u16
}

impl FrostMotion {
    pub fn begin(&mut self, frame: MotionFrame, duration: Duration) {
        self.begin_with_phases(frame, crate::MotionPhases::for_duration(duration));
    }

    pub fn begin_with_phases(&mut self, frame: MotionFrame, phases: crate::MotionPhases) {
        let duration = MotionTimings::resolve(frame, phases.duration());
        self.started_at = (!duration.is_zero()).then_some(frame.now);
        self.duration = duration;
        self.phases = phases;
    }

    pub fn cancel(&mut self) {
        self.started_at = None;
        self.duration = Duration::ZERO;
    }

    pub fn is_active(&self, frame: MotionFrame) -> bool {
        self.started_at
            .is_some_and(|started_at| frame.now.saturating_sub(started_at) < self.duration)
    }

    /// Returns whether the host should request another animation redraw. It
    /// becomes false immediately for Reduced Motion and after the end frame.
    pub fn requests_redraw(&self, frame: MotionFrame) -> bool {
        self.next_redraw_in(frame).is_some()
    }

    pub fn next_redraw_in(&self, frame: MotionFrame) -> Option<Duration> {
        if frame.reduced_motion {
            return None;
        }
        let remaining = self
            .duration
            .saturating_sub(frame.now.saturating_sub(self.started_at?));
        (!remaining.is_zero()).then_some(remaining.min(ANIMATION_FRAME_INTERVAL))
    }

    pub fn progress(&self, frame: MotionFrame, entering: bool) -> u16 {
        let Some(started_at) = self.started_at else {
            return if entering { 1_000 } else { 0 };
        };
        if self.duration.is_zero() {
            return if entering { 1_000 } else { 0 };
        }
        let elapsed = frame.now.saturating_sub(started_at).as_millis();
        let duration = self.duration.as_millis().max(1);
        let normalized = (elapsed.saturating_mul(1_000) / duration).min(1_000) as u16;
        if entering {
            self.phases.progress(normalized)
        } else {
            1_000 - self.phases.progress(normalized)
        }
    }
}

/// Cubic easing in thousandths, avoiding floating point and preserving stable
/// visual tests across platforms.
pub const fn ease_out_cubic(value: u16) -> u16 {
    let inverse = 1_000_u32.saturating_sub(value as u32);
    let cubed = inverse.saturating_mul(inverse).saturating_mul(inverse) / 1_000_000;
    1_000_u16.saturating_sub(cubed as u16)
}

pub const fn ease_in_cubic(value: u16) -> u16 {
    let value = value as u32;
    (value.saturating_mul(value).saturating_mul(value) / 1_000_000) as u16
}

/// State used by new components. It maps directly to the legacy
/// `ComponentState` but names `pressed` rather than an implementation detail.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ComponentVisualState {
    pub focused: bool,
    pub selected: bool,
    pub pressed: bool,
    pub disabled: bool,
}

/// Inputs shared by every Glacier component render. Components accept the
/// legacy theme overloads too, so screen migration can be incremental.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderContext {
    pub buttons: Option<crate::components::ButtonFrame>,
    pub theme: ThemeTokens,
    pub motion: MotionFrame,
    pub transitions: MotionTransitions,
    pub capabilities: RenderCapabilities,
}

impl RenderContext {
    pub fn from_theme(
        theme: &TundraTheme,
        motion: MotionFrame,
        capabilities: RenderCapabilities,
    ) -> Self {
        let mut theme = theme.clone();
        if capabilities.color == ColorCapability::TrueColor {
            // Resolve before deriving soft accents, pressed colors and text
            // contrast, so customized terminal palettes participate in them.
            let colors = capabilities.terminal_colors;
            theme.background = colors.resolve(theme.background, false);
            theme.foreground = colors.resolve(theme.foreground, true);
            theme.accent_color = colors.resolve(theme.accent_color, true);
            theme.muted = colors.resolve(theme.muted, true);
            theme.error = colors.resolve(theme.error, true);
            theme.border_color = colors.resolve(theme.border_color, true);
        }
        Self {
            theme: theme.tokens().for_capability(capabilities.color),
            buttons: theme.buttons.clone(),
            motion,
            transitions: MotionTransitions::default(),
            capabilities,
        }
    }

    pub fn from_theme_with_transitions(
        theme: &TundraTheme,
        motion: MotionFrame,
        transitions: MotionTransitions,
        capabilities: RenderCapabilities,
    ) -> Self {
        let mut context = Self::from_theme(theme, motion, capabilities);
        context.transitions = transitions;
        context.apply_transition_colors();
        context
    }

    /// Light transitions preserve the same content and hit-test geometry.
    pub fn page_area(&self, area: ratatui::layout::Rect) -> ratatui::layout::Rect {
        area
    }

    pub fn overlay_interaction_ready(&self) -> bool {
        self.transitions
            .overlay
            .is_none_or(MotionTransition::interaction_ready)
    }

    fn apply_transition_colors(&mut self) {
        if self.capabilities.color == ColorCapability::Ansi {
            return;
        }
        let Some(transition) = self
            .transitions
            .overlay
            .filter(|transition| {
                transition.active && transition.direction != MotionDirection::Exiting
            })
            .or_else(|| {
                self.transitions
                    .focus
                    .filter(|transition| transition.active)
            })
        else {
            return;
        };
        let progress = if matches!(
            transition.kind,
            MotionTransitionKind::Focus | MotionTransitionKind::Page
        ) || matches!(transition.direction, MotionDirection::Replacing)
        {
            transition.phase_progress
        } else {
            transition.progress
        };
        self.theme.border = interpolate_color(self.theme.canvas, self.theme.border, progress);
        self.theme.focus = interpolate_color(self.theme.border, self.theme.focus, progress);
        if !matches!(transition.kind, MotionTransitionKind::Focus) {
            self.theme.raised = interpolate_color(self.theme.surface, self.theme.raised, progress);
            self.theme.accent_strong =
                interpolate_color(self.theme.border, self.theme.accent_strong, progress);
        }
    }

    /// Convenience boundary for hosts that persist a Full/Reduced preference
    /// outside the UI crate. Keeping this as a boolean avoids making the UI
    /// depend directly on the storage format.
    pub fn from_theme_with_motion_preference(
        theme: &TundraTheme,
        now: Duration,
        reduced_motion: bool,
        capabilities: RenderCapabilities,
    ) -> Self {
        Self::from_theme(
            theme,
            MotionFrame {
                now,
                delta: Duration::ZERO,
                reduced_motion,
                animation_speed_percent: 100,
            },
            capabilities,
        )
    }

    /// Compatibility theme derived exclusively from this frame's resolved
    /// tokens. This lets legacy renderers participate in context-aware paths
    /// without losing ANSI capability resolution or user colours.
    pub fn compatibility_theme(&self) -> TundraTheme {
        TundraTheme {
            color_capability: self.capabilities.color,
            buttons: self.buttons.clone(),
            resolved_tokens: Some(self.theme),
            background: self.theme.canvas,
            foreground: self.theme.text,
            accent_color: self.theme.accent,
            muted: self.theme.muted,
            error: self.theme.danger,
            border_color: self.theme.border,
            border_shape: self.theme.border_shape,
        }
    }
}

pub(crate) fn interpolate_color(from: Color, to: Color, progress: u16) -> Color {
    let progress = progress.min(1_000);
    let (Color::Rgb(fr, fg, fb), Color::Rgb(tr, tg, tb)) = (from, to) else {
        return if progress < 500 { from } else { to };
    };
    let channel = |from: u8, to: u8| {
        let from = i32::from(from);
        let delta = i32::from(to) - from;
        (from + delta * i32::from(progress) / 1_000).clamp(0, 255) as u8
    };
    Color::Rgb(channel(fr, tr), channel(fg, tg), channel(fb, tb))
}

impl Default for RenderContext {
    fn default() -> Self {
        Self::from_theme(
            &TundraTheme::default(),
            MotionFrame::default(),
            RenderCapabilities::default(),
        )
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BorderShape {
    #[default]
    Rounded,
    Square,
}

impl BorderShape {
    pub const fn border_type(self) -> BorderType {
        match self {
            Self::Rounded => BorderType::Rounded,
            Self::Square => BorderType::Plain,
        }
    }
}

/// Compatibility facade for existing screen models. Its default values are
/// Tundra, and all richer token roles are available through `tokens()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TundraTheme {
    pub color_capability: ColorCapability,
    pub buttons: Option<crate::components::ButtonFrame>,
    #[doc(hidden)]
    pub resolved_tokens: Option<ThemeTokens>,
    pub background: Color,
    pub foreground: Color,
    /// Color used for selected items, focus affordances, and other emphasis.
    pub accent_color: Color,
    pub muted: Color,
    pub error: Color,
    pub border_color: Color,
    pub border_shape: BorderShape,
}

impl TundraTheme {
    /// Semantic LSH roles resolve through the active theme on every frame.
    pub fn syntax_style(&self, kind: app::editor::syntax::HighlightKind) -> Style {
        use app::editor::syntax::HighlightKind as K;
        let tokens = self.tokens();
        match kind {
            K::Other => self.body_style(),
            K::Comment => self.muted_style().add_modifier(Modifier::ITALIC),
            K::String | K::MarkupInserted => Style::default().fg(tokens.success),
            K::ConstantLanguage | K::ConstantNumeric | K::MarkupChanged => {
                Style::default().fg(tokens.warning)
            }
            K::KeywordControl | K::KeywordOther | K::StorageType => Style::default()
                .fg(self.accent_color)
                .add_modifier(Modifier::BOLD),
            K::KeywordPreprocessor | K::StorageAnnotation | K::MetaHeader => {
                Style::default().fg(tokens.accent_strong)
            }
            K::Variable => self.body_style(),
            K::Method | K::MarkupList => Style::default().fg(self.accent_color),
            K::MarkupDeleted => self.error_style(),
            K::MarkupHeading => Style::default()
                .fg(self.accent_color)
                .add_modifier(Modifier::BOLD),
            K::MarkupBold => self.body_style().add_modifier(Modifier::BOLD),
            K::MarkupItalic => self.body_style().add_modifier(Modifier::ITALIC),
            K::MarkupStrikethrough => self.body_style().add_modifier(Modifier::CROSSED_OUT),
            K::MarkupLink => Style::default()
                .fg(self.accent_color)
                .add_modifier(Modifier::UNDERLINED),
        }
    }

    pub fn default_dark() -> Self {
        let tokens = ThemeTokens::glacier_night();
        Self {
            color_capability: ColorCapability::TrueColor,
            buttons: None,
            resolved_tokens: None,
            background: tokens.canvas,
            foreground: tokens.text,
            accent_color: tokens.accent,
            muted: tokens.muted,
            error: tokens.danger,
            border_color: tokens.border,
            border_shape: BorderShape::Rounded,
        }
    }

    pub fn from_color_scheme(scheme: &ascii_assets::ColorScheme) -> Self {
        let mut theme = Self::default_dark();
        let mut tokens = ThemeTokens::glacier_night();
        tokens.canvas = Color::from_u32(scheme.canvas);
        tokens.surface = Color::from_u32(scheme.surface);
        tokens.raised = Color::from_u32(scheme.raised);
        tokens.text = Color::from_u32(scheme.text);
        tokens.muted = Color::from_u32(scheme.muted);
        tokens.border = Color::from_u32(scheme.border);
        tokens.danger = Color::from_u32(scheme.danger);
        tokens = tokens.with_accent(Color::from_u32(scheme.accent));
        if scheme.id != "tundra" {
            tokens.editor_canvas = tokens.canvas;
            tokens.focus = tokens.accent;
            if contrast_text(tokens.surface) == Some(Color::Black) {
                tokens.success = Color::Rgb(0x19, 0x58, 0x32);
                tokens.warning = Color::Rgb(0x75, 0x45, 0x0b);
                tokens.accent_strong = tokens.accent;
            }
        }
        theme.background = tokens.canvas;
        theme.foreground = tokens.text;
        theme.accent_color = tokens.accent;
        theme.muted = tokens.muted;
        theme.border_color = tokens.border;
        theme.error = tokens.danger;
        theme.resolved_tokens = Some(tokens);
        theme
    }

    pub fn with_border_shape(mut self, border_shape: BorderShape) -> Self {
        self.border_shape = border_shape;
        self
    }

    pub fn with_border_color(mut self, border_color: Color) -> Self {
        self.border_color = border_color;
        self
    }

    pub fn with_accent_color(mut self, accent_color: Color) -> Self {
        self.accent_color = accent_color;
        self
    }

    pub fn tokens(&self) -> ThemeTokens {
        if self.color_capability == ColorCapability::Ansi
            && let Some(mut tokens) = self.resolved_tokens
        {
            // Local labels can carry status colors; the classic accent and surfaces stay fixed.
            tokens.text = self.foreground;
            tokens.border_shape = self.border_shape;
            return tokens;
        }
        let mut tokens = self
            .resolved_tokens
            .unwrap_or_default()
            .with_accent(self.accent_color);
        tokens.border_shape = self.border_shape;
        tokens.canvas = self.background;
        tokens.text = self.foreground;
        tokens.muted = self.muted;
        tokens.border = self.border_color;
        tokens.danger = self.error;
        tokens.for_capability(self.color_capability)
    }

    pub const fn border_type(&self) -> BorderType {
        self.border_shape.border_type()
    }

    pub fn block(&self) -> Block<'static> {
        Block::default()
            .border_type(self.border_type())
            .border_style(self.border_style())
    }

    pub fn border_style(&self) -> Style {
        let tokens = self.tokens();
        solid_border_style(Style::default().fg(tokens.border).bg(tokens.canvas))
    }

    pub fn keyboard_focus_visible(&self) -> bool {
        self.buttons
            .as_ref()
            .is_none_or(|frame| frame.keyboard_focus_visible)
    }

    pub fn selectable_border_style(&self, selected: bool) -> Style {
        let tokens = self.tokens();
        let color = if selected
            && self.keyboard_focus_visible()
            && self.color_capability == ColorCapability::TrueColor
        {
            tokens.focus
        } else {
            tokens.border
        };
        solid_border_style(Style::default().fg(color).bg(self.background))
    }

    pub fn title_style(&self) -> Style {
        let tokens = self.tokens();
        Style::default()
            .fg(tokens.text)
            .bg(tokens.canvas)
            .add_modifier(Modifier::BOLD)
    }

    /// Pointer hover and keyboard focus use the same unmodified accent.
    pub fn button_hover_color(&self) -> Color {
        self.button_accent_color()
    }

    pub(crate) fn button_hover_fill(&self) -> Color {
        let accent = self.button_accent_color();
        color_rgb(accent).map_or(accent, |(r, g, b)| lighten(Color::Rgb(r, g, b), 14))
    }

    /// Press feedback: move each RGB channel 35% toward white.
    pub fn button_pressed_color(&self) -> Color {
        if self.color_capability == ColorCapability::Ansi {
            return self.tokens().accent_strong;
        }
        self.buttons.as_ref().map_or_else(
            || {
                color_rgb(self.accent_color).map_or(self.accent_color, |(r, g, b)| {
                    lighten(Color::Rgb(r, g, b), 35)
                })
            },
            |frame| frame.pressed_color,
        )
    }

    pub fn button_accent_color(&self) -> Color {
        if self.color_capability == ColorCapability::Ansi {
            return self.tokens().accent;
        }
        self.buttons
            .as_ref()
            .map_or(self.accent_color, |frame| frame.accent)
    }

    /// Unavailable actions use neutral gray in both true-color and ANSI
    /// terminals. Clear inherited emphasis and local selection fills so a
    /// disabled control cannot look focused, pressed, or selected.
    pub fn disabled_style(&self) -> Style {
        Style::default()
            .fg(Color::DarkGray)
            .bg(self
                .buttons
                .as_ref()
                .map_or(self.background, |frame| frame.background))
            .remove_modifier(Modifier::all())
    }

    pub fn body_style(&self) -> Style {
        Style::default().fg(self.foreground).bg(self.background)
    }

    pub(crate) fn readable_foreground_on(&self, preferred: Color, background: Color) -> Color {
        let preferred =
            if self.color_capability == ColorCapability::Ansi && preferred == Color::Green {
                Color::LightGreen
            } else {
                preferred
            };
        readable_foreground(preferred, background)
    }

    /// Retain a configured text color when it meets normal-text contrast;
    /// otherwise move it toward readable black or white on the active canvas.
    pub fn readable_text_color(&self, preferred: Color) -> Color {
        let (Some(foreground), Some(background)) = (
            relative_luminance(preferred),
            relative_luminance(self.background),
        ) else {
            return self.foreground;
        };
        let contrast = |luminance: f64| {
            (luminance.max(background) + 0.05) / (luminance.min(background) + 0.05)
        };
        if contrast(foreground) >= 4.5 {
            return preferred;
        }
        let target = contrast_text(self.background).unwrap();
        if self.color_capability == ColorCapability::Ansi {
            return target;
        }
        let (r, g, b) = color_rgb(preferred).unwrap();
        let (tr, tg, tb) = color_rgb(target).unwrap();
        (1..=100)
            .map(|percent| mix(Color::Rgb(tr, tg, tb), Color::Rgb(r, g, b), percent))
            .find(|color| contrast(relative_luminance(*color).unwrap()) >= 4.5)
            .unwrap_or(target)
    }

    pub fn surface_style(&self) -> Style {
        let tokens = self.tokens();
        Style::default()
            .fg(readable_foreground(tokens.text, tokens.surface))
            .bg(tokens.surface)
    }

    pub fn raised_style(&self) -> Style {
        let tokens = self.tokens();
        Style::default().fg(tokens.text).bg(tokens.raised)
    }

    pub fn muted_style(&self) -> Style {
        Style::default().fg(self.muted).bg(self.background)
    }

    pub fn error_style(&self) -> Style {
        Style::default().fg(self.error).bg(self.background)
    }
}

/// Keep text focus modifiers off box-drawing glyphs so the configured border
/// remains solid and does not gain an extra font underline.
pub(crate) fn solid_border_style(style: Style) -> Style {
    style.remove_modifier(Modifier::BOLD | Modifier::UNDERLINED)
}

impl Default for TundraTheme {
    fn default() -> Self {
        Self::default_dark()
    }
}

fn contrast_text(background: Color) -> Option<Color> {
    let luminance = relative_luminance(background)?;
    let black_contrast = (luminance + 0.05) / 0.05;
    let white_contrast = 1.05 / (luminance + 0.05);
    Some(if black_contrast >= white_contrast {
        Color::Black
    } else {
        Color::White
    })
}

pub(crate) fn readable_foreground(preferred: Color, background: Color) -> Color {
    let (Some(foreground), Some(background_luminance)) = (
        relative_luminance(preferred),
        relative_luminance(background),
    ) else {
        return preferred;
    };
    let contrast = (foreground.max(background_luminance) + 0.05)
        / (foreground.min(background_luminance) + 0.05);
    if contrast >= 4.5 {
        preferred
    } else {
        contrast_text(background).unwrap_or(preferred)
    }
}

fn relative_luminance(color: Color) -> Option<f64> {
    let (red, green, blue) = color_rgb(color)?;
    let linear = |channel: u8| {
        let channel = f64::from(channel) / 255.0;
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    };
    Some(0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue))
}

pub(crate) fn color_rgb(color: Color) -> Option<(u8, u8, u8)> {
    const ANSI: [(u8, u8, u8); 16] = [
        (0, 0, 0),
        (128, 0, 0),
        (0, 128, 0),
        (128, 128, 0),
        (0, 0, 128),
        (128, 0, 128),
        (0, 128, 128),
        (192, 192, 192),
        (128, 128, 128),
        (255, 0, 0),
        (0, 255, 0),
        (255, 255, 0),
        (0, 0, 255),
        (255, 0, 255),
        (0, 255, 255),
        (255, 255, 255),
    ];
    let index = match color {
        Color::Reset => return None,
        Color::Rgb(red, green, blue) => return Some((red, green, blue)),
        Color::Indexed(index @ 16..=231) => {
            const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
            let index = usize::from(index - 16);
            return Some((LEVELS[index / 36], LEVELS[index / 6 % 6], LEVELS[index % 6]));
        }
        Color::Indexed(index @ 232..=255) => {
            let gray = 8 + (index - 232) * 10;
            return Some((gray, gray, gray));
        }
        Color::Indexed(index) => usize::from(index),
        Color::Black => 0,
        Color::Red => 1,
        Color::Green => 2,
        Color::Yellow => 3,
        Color::Blue => 4,
        Color::Magenta => 5,
        Color::Cyan => 6,
        Color::Gray => 7,
        Color::DarkGray => 8,
        Color::LightRed => 9,
        Color::LightGreen => 10,
        Color::LightYellow => 11,
        Color::LightBlue => 12,
        Color::LightMagenta => 13,
        Color::LightCyan => 14,
        Color::White => 15,
    };
    Some(ANSI[index])
}

fn mix(foreground: Color, background: Color, foreground_percent: u8) -> Color {
    let (Color::Rgb(fr, fg, fb), Color::Rgb(br, bg, bb)) = (foreground, background) else {
        return Color::DarkGray;
    };
    let foreground_percent = u16::from(foreground_percent.min(100));
    let background_percent = 100_u16.saturating_sub(foreground_percent);
    let mix_channel = |foreground: u8, background: u8| {
        ((u16::from(foreground) * foreground_percent + u16::from(background) * background_percent)
            / 100) as u8
    };
    Color::Rgb(
        mix_channel(fr, br),
        mix_channel(fg, bg),
        mix_channel(fb, bb),
    )
}

pub(crate) fn lighten(color: Color, amount: u8) -> Color {
    let Color::Rgb(red, green, blue) = color else {
        return match color {
            Color::Cyan => Color::LightCyan,
            Color::Red => Color::LightRed,
            Color::Green => Color::LightGreen,
            Color::Yellow => Color::LightYellow,
            Color::Blue => Color::LightBlue,
            Color::Magenta => Color::LightMagenta,
            other => other,
        };
    };
    let lift = |channel: u8| {
        channel.saturating_add(((255_u16 - u16::from(channel)) * u16::from(amount) / 100) as u8)
    };
    Color::Rgb(lift(red), lift(green), lift(blue))
}
