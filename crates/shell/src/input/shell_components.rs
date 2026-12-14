use crate::CellPosition;
use ratatui::layout::Rect;
use ui::{HitKind, HitLayer, HitMap, HitTarget, Point, UiId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShellComponent {
    CompactHome,
    TopBar,
    BackButton,
    HelpButton,
    HelpDialog,
    FirstRunGuide,
    Home,
    ClockButton,
    Music,
    Browser,
    Clock,
    ClockNewButton,
    ClockEntryList,
    ClockCreateDialog,
    ClockCreateInput,
    ClockCreateAlarmButton,
    ClockCreateCountdownButton,
    ClockCreateCancelButton,
    Diagnostics,
    Logs,
    Management,
    SystemStatus,
    DiagnosticsRepairDialog,
    HomeEdit,
    SetupReviewLanguageTime,
    SetupReviewThemeFrame,
    SetupLanguage,
    SetupTimezone,
    SetupColorMode,
    SetupTheme,
    SetupBorder,
    SetupIcons,
    SetupMotion,
    SetupDefaults,
    SetupBack,
    SetupNext,
    Explorer,
    Launcher,
    CommandLine,
    Editor,
    Settings,
    StatusBar,
    ExitDialog,
    TimeSyncDialog,
    NotificationDialog,
    ContextMenu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShellHitLayer {
    ShellModal,
    ShellChrome,
    AppOverlay,
    AppContent,
}

impl From<ShellHitLayer> for HitLayer {
    fn from(layer: ShellHitLayer) -> Self {
        match layer {
            ShellHitLayer::ShellModal => Self::ShellModal,
            ShellHitLayer::ShellChrome => Self::ShellChrome,
            ShellHitLayer::AppOverlay => Self::AppOverlay,
            ShellHitLayer::AppContent => Self::AppContent,
        }
    }
}

impl ShellComponent {
    pub(crate) fn focus_id(self) -> UiId {
        UiId::new(self.label())
    }

    pub(crate) fn from_focus_id(id: &UiId, focus_order: &[Self]) -> Option<Self> {
        focus_order
            .iter()
            .copied()
            .find(|component| component.label() == id.as_str())
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::CompactHome => "CompactHome",
            Self::TopBar => "TopBar",
            Self::BackButton => "BackButton",
            Self::HelpButton => "HelpButton",
            Self::HelpDialog => "HelpDialog",
            Self::FirstRunGuide => "FirstRunGuide",
            Self::Home => "Home",
            Self::ClockButton => "ClockButton",
            Self::Music => "Music",
            Self::Browser => "Browser",
            Self::Clock => "Clock",
            Self::ClockNewButton => "ClockNewButton",
            Self::ClockEntryList => "ClockEntryList",
            Self::ClockCreateDialog => "ClockCreateDialog",
            Self::ClockCreateInput => "ClockCreateInput",
            Self::ClockCreateAlarmButton => "ClockCreateAlarmButton",
            Self::ClockCreateCountdownButton => "ClockCreateCountdownButton",
            Self::ClockCreateCancelButton => "ClockCreateCancelButton",
            Self::Diagnostics => "Diagnostics",
            Self::Logs => "Logs",
            Self::Management => "Management",
            Self::SystemStatus => "SystemStatus",
            Self::DiagnosticsRepairDialog => "DiagnosticsRepairDialog",
            Self::HomeEdit => "HomeEdit",
            Self::SetupReviewLanguageTime => "SetupReviewLanguageTime",
            Self::SetupReviewThemeFrame => "SetupReviewThemeFrame",
            Self::SetupLanguage => "SetupLanguage",
            Self::SetupTimezone => "SetupTimezone",
            Self::SetupColorMode => "SetupColorMode",
            Self::SetupTheme => "SetupTheme",
            Self::SetupBorder => "SetupBorder",
            Self::SetupIcons => "SetupIcons",
            Self::SetupMotion => "SetupMotion",
            Self::SetupDefaults => "SetupDefaults",
            Self::SetupBack => "SetupBack",
            Self::SetupNext => "SetupNext",
            Self::Explorer => "Explorer",
            Self::Launcher => "Launcher",
            Self::CommandLine => "CommandLine",
            Self::Editor => "Editor",
            Self::Settings => "Settings",
            Self::StatusBar => "StatusBar",
            Self::ExitDialog => "ExitDialog",
            Self::TimeSyncDialog => "TimeSyncDialog",
            Self::NotificationDialog => "NotificationDialog",
            Self::ContextMenu => "ContextMenu",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickKind {
    Single,
    Double,
}

// Shell-facing hit region data retained for compatibility with existing routing APIs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellHitRegion {
    pub component: ShellComponent,
    pub area: Rect,
    pub layer: ShellHitLayer,
}

impl ShellHitRegion {
    pub const fn new(component: ShellComponent, area: Rect, layer: ShellHitLayer) -> Self {
        Self {
            component,
            area,
            layer,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellHitMap {
    terminal_size: CellPosition,
    pub(crate) generation: u64,
    regions: Vec<ShellHitRegion>,
    hit_map: HitMap,
    region_ids: Vec<UiId>,
}

impl ShellHitMap {
    pub(crate) fn new(
        terminal_size: CellPosition,
        generation: u64,
        regions: Vec<ShellHitRegion>,
    ) -> Self {
        let mut hit_map = HitMap::new();
        let mut region_ids = Vec::with_capacity(regions.len());

        for (index, region) in regions.iter().enumerate() {
            let id = UiId::new(format!("shell-hit-region-{index}"));
            hit_map.register(
                HitTarget::new(id.clone(), region.area, HitKind::custom("shell-hit-region"))
                    .with_layer(region.layer.into()),
            );
            region_ids.push(id);
        }

        Self {
            terminal_size,
            generation,
            regions,
            hit_map,
            region_ids,
        }
    }

    pub(crate) fn empty(terminal_size: CellPosition) -> Self {
        Self::new(terminal_size, 0, Vec::new())
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn terminal_size(&self) -> CellPosition {
        self.terminal_size
    }

    pub fn regions(&self) -> &[ShellHitRegion] {
        &self.regions
    }

    pub fn region_at(&self, coordinates: CellPosition) -> Option<&ShellHitRegion> {
        let target = self.hit_map.hit(Point::new(coordinates.0, coordinates.1))?;
        let index = self.region_ids.iter().position(|id| id == &target.id)?;
        self.regions.get(index)
    }

    pub fn target_at(&self, coordinates: CellPosition) -> Option<ShellComponent> {
        self.region_at(coordinates).map(|region| region.component)
    }

    pub fn layer_at(&self, coordinates: CellPosition) -> Option<ShellHitLayer> {
        self.region_at(coordinates).map(|region| region.layer)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellPopup {
    pub owner: Option<ShellComponent>,
    pub anchor: CellPosition,
}
