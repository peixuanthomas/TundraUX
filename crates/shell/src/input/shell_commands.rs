use crate::{
    CellPosition, ClickKind, InputEvent, InputKey, InputModifiers, KeyInput, MouseInput,
    ShellComponent, ShellScreen,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellCommand {
    ToggleTasks,
    PageAction(crate::PageInstanceId, Box<ShellCommand>),
    PageCloseBackground(crate::PageInstanceId),
    PageCloseCancelTasks(crate::PageInstanceId),
    PageCloseStay(crate::PageInstanceId),
    ConfirmWindowClose,
    CancelWindowClose,
    ManagementDiscardForm(crate::PageInstanceId, bool),
    BrowserInput(InputEvent),
    OpenLogs,
    LogsKey(KeyInput),
    LogsFormInput(InputEvent),
    LogsPointer(MouseInput),
    ManagementKey(KeyInput),
    ManagementPointer(MouseInput),
    TouchPagesPointer(MouseInput),
    CancelPointerGesture,
    ManagementPaste(String),
    Noop,
    Tick,
    Shutdown,
    RequestExit,
    ConfirmExit,
    Restart,
    RestartWithArguments(Vec<String>),
    RepairResourcesAndRestart,
    PowerOff,
    Reboot,
    CancelExit,
    OpenLatestCrashReport,
    CopyLatestCrashSummary,
    FocusNext,
    FocusPrevious,
    SetupPreviousStep,
    SetupPrimaryAction,
    SetupUseDefaults,
    CloseFirstRunGuide,
    SetupLanguageDelta(isize),
    SetupTimezoneDelta(isize),
    SetupThemeDelta(isize),
    SetupListPage(isize),
    SetupFocus(isize),
    SetupChoice(isize),
    SetupActivateFocused {
        enter: bool,
    },
    ActivateSetup {
        target: ShellComponent,
        coordinates: CellPosition,
    },
    HomeEdit,
    HomeContextInput(InputEvent),
    HomeMove(isize),
    HomeCancelDrag,
    HomeDragUpdate(CellPosition),
    HomeDrop(CellPosition),
    HomeEntryLeft,
    HomeEntryRight,
    HomeEntryUp,
    HomeEntryDown,
    HomeFirstEntry,
    HomeLastEntry,
    ActivateSelectedHomeEntry,
    SelectHomeEntryAt(CellPosition),
    ActivateHomeEntryAt(CellPosition, ClickKind),
    OpenExplorer,
    OpenPageHelp,
    ClosePageHelp,
    ScrollPageHelp(isize, bool),
    CloseExplorer,
    OpenLauncher,
    CloseLauncher,
    CloseCommandLine,
    RequestCommandLineClose,
    ConfirmCommandLineClose(crate::PageInstanceId),
    CommandLineKey(KeyInput),
    CommandLinePaste(String),
    LauncherNext,
    LauncherPrevious,
    LauncherDown,
    LauncherUp,
    LauncherMove(isize),
    LauncherOrganize,
    LauncherAdd,
    LauncherPageUp,
    LauncherPageDown,
    LauncherFirst,
    LauncherLast,
    LauncherActivate,
    LauncherToggleView,
    LauncherRemove,
    DeleteLauncherWindow(workspace_protocol::SessionId),
    ConfirmSavedApp {
        id: String,
        new_session: bool,
    },
    LauncherRefresh,
    LauncherRunSettings,
    LauncherContextMenu(CellPosition),
    LauncherEntryInput(InputEvent),
    LauncherSearchInput(InputEvent),
    LauncherRunSettingsKey(KeyInput),
    LauncherRunSettingsPaste(String),
    LauncherRunSettingsPointer(MouseInput),
    LauncherToggleConfirmationAction,
    LauncherConfirm,
    LauncherCancelConfirmation,
    LauncherPointer(CellPosition, ClickKind),
    LauncherDragUpdate(CellPosition),
    LauncherDrop(CellPosition),
    LauncherCancelDrag,
    LauncherScroll(i8),
    ExplorerAddToLauncher,
    OpenEditor,
    ScriptReturn(crate::PageInstanceId),
    CloseEditor,
    EditorKey(KeyInput),
    EditorPaste(String),
    EditorPointer(MouseInput),
    OpenSettings,
    CloseSettings,
    SettingsKey(KeyInput),
    SettingsFormInput(InputEvent),
    SettingsPointer(MouseInput),
    SettingsRestoreDefaultsConfirmed,
    SettingsResetConfirmed(workspace_protocol::ResetTarget),
    BrowserSettingConfirmed(u64),
    SettingsWeatherLocationConfirmed,
    EditorSaveAndClose,
    EditorDiscardAndClose,
    EditorCancelClose,
    EditorSaveAndOpen,
    EditorDiscardAndOpen,
    EditorCancelOpen,
    ExplorerNext,
    ExplorerPrevious,
    ExplorerMoveFocus(bool),
    ExplorerActivateFocus,
    ExplorerMoveQuickLocation(InputKey),
    ExplorerCancelSelection,
    ExplorerClearFilter,
    ExplorerNextExtend,
    ExplorerPreviousExtend,
    ExplorerSelectAll,
    ExplorerInvertSelection,
    ExplorerClearSelection,
    ExplorerNavigateSelection(InputKey, file_service::ExplorerSelectionMode),
    ExplorerContextMenu,
    ExplorerContextItem(usize),
    ExplorerToggleFocused,
    ExplorerOpenSelected,
    ConfirmPicker,
    ExplorerSavePickerInput(InputEvent),
    ExplorerOpenParent,
    ExplorerOpenBack,
    ExplorerToolbarShortcut(ui::ExplorerToolbarAction),
    ExplorerOpenForward,
    ExplorerToggleHidden,
    ExplorerToggleSystem,
    ExplorerToggleExtensions,
    ExplorerToggleFoldersFirst,
    ExplorerToggleCaseSensitiveSort,
    ExplorerToggleSidebar,
    ExplorerToggleSizeFormat,
    ExplorerToggleDateZone,
    ExplorerToggleDeleteConfirmation,
    ExplorerToggleConflictConfirmation,
    ExplorerSortName,
    ExplorerSortType,
    ExplorerSortSize,
    ExplorerSortModified,
    ExplorerCopy,
    ExplorerCut,
    ExplorerPaste,
    ExplorerUndo,
    ExplorerDelete,
    ExplorerConfirmDelete,
    ExplorerRestore,
    ExplorerDumpTrash,
    ExplorerConfirmDumpTrash,
    ExplorerRestoreKeepBoth,
    ExplorerRestoreReplace,
    ExplorerRestoreCancel,
    ExplorerConflictKeepBoth,
    ExplorerConflictReplace,
    ExplorerConflictSkip,
    ExplorerConflictCancel,
    ExplorerConflictToggleApplyToRemaining,
    ExplorerCancelOperation,
    ExplorerOverlayPrevious,
    ExplorerOverlayNext,
    ExplorerOverlayActivate,
    ExplorerSelectAt(CellPosition, ClickKind),
    ExplorerPointerDown(CellPosition, ClickKind, InputModifiers),
    ExplorerDragUpdate(CellPosition, InputModifiers),
    ExplorerDrop(CellPosition, InputModifiers),
    ExplorerCancelDrag,
    ExplorerScroll(i8),
    BeginExplorerSearch,
    BeginExplorerAddress,
    BeginExplorerNewFolder,
    BeginExplorerNewTextFile,
    BeginExplorerRename,
    AppendExplorerChar(char),
    ExplorerToggleSelection,
    ExplorerEditInput(InputEvent),
    ExplorerArchiveInput(InputEvent),
    ExplorerBackspace,
    SubmitExplorerInput,
    CancelExplorerInput,
    OpenUserManagement,
    OpenClock,
    CloseClock,
    OpenDiagnostics,
    CloseDiagnostics,
    OpenSystemStatus,
    CloseSystemStatus,
    SystemStatusBack,
    SystemStatusActivateSelectedWidget,
    SystemStatusFocusNext,
    SystemStatusFocusPrevious,
    SystemStatusActivateFocus,
    SystemStatusSelectWidget(ui::SystemStatusWidgetKind),
    SystemStatusSelectWidgetDirection(i8, i8),
    SystemStatusBeginEdit,
    SystemStatusDiagnostics,
    SystemStatusRequestCancelEdit,
    SystemStatusDiscardEdit,
    SystemStatusContinueEdit,
    SystemStatusToggleDiscardAction,
    SystemStatusSaveDashboard,
    SystemStatusOpenAddPicker,
    SystemStatusCloseAddPicker,
    SystemStatusPickerInput(InputEvent),
    SystemStatusPickerPrevious,
    SystemStatusPickerNext,
    SystemStatusPickerScrollTo(usize),
    SystemStatusPickerSelect(usize),
    SystemStatusPickerActivate,
    SystemStatusPickerActivateAt(usize),
    SystemStatusCycleWidgetSize,
    SystemStatusOpenSizePicker,
    SystemStatusCloseSizePicker,
    SystemStatusSizePickerPrevious,
    SystemStatusSizePickerNext,
    SystemStatusSizePickerSelect(usize),
    SystemStatusSizePickerActivate,
    SystemStatusSizePickerActivateAt(usize),
    SystemStatusOpenWidgetQuickMenu(ui::SystemStatusWidgetKind, CellPosition),
    SystemStatusOpenAddQuickMenu(CellPosition),
    SystemStatusRemoveWidget,
    SystemStatusMoveWidget(i16, i16),
    SystemStatusWidgetPointerDown(ui::SystemStatusWidgetKind, CellPosition),
    SystemStatusOpenWidget(ui::SystemStatusWidgetKind),
    SystemStatusWidgetDrag(CellPosition),
    SystemStatusWidgetDrop(CellPosition),
    SystemStatusTab(ui::SystemStatusTab),
    SystemStatusPrevious,
    SystemStatusNext,
    SystemStatusPageUp,
    SystemStatusPageDown,
    SystemStatusFirst,
    SystemStatusLast,
    SystemStatusSelectRow(usize),
    SortTable(usize),
    SystemStatusSortProcesses(ui::SystemStatusProcessSortColumn),
    SystemStatusScroll(i8),
    SystemStatusRefresh,
    SystemStatusScrollbarPointerDown(CellPosition),
    SystemStatusScrollbarDrag(CellPosition),
    SystemStatusScrollbarPointerUp,
    DiagnosticsHealthTab,
    DiagnosticsLogsTab,
    DiagnosticsIncidentsTab,
    DiagnosticsPrevious,
    DiagnosticsNext,
    DiagnosticsPageUp,
    DiagnosticsPageDown,
    DiagnosticsFirst,
    DiagnosticsLast,
    DiagnosticsSelectIndex(usize),
    DiagnosticsScrollbarPointerDown(CellPosition),
    DiagnosticsScrollbarDrag(CellPosition),
    DiagnosticsScrollbarPointerUp,
    DiagnosticsRescan,
    DiagnosticsPreviewSelectedRepair,
    DiagnosticsPreviewAllRepairs,
    DiagnosticsCancelRepair,
    DiagnosticsConfirmRepair,
    DiagnosticsRepairPrevious,
    DiagnosticsRepairNext,
    DiagnosticsRepairToggleAction,
    DiagnosticsSelectRepairItem(usize),
    DiagnosticsCopySummary,
    DiagnosticsOpenLogsInExplorer,
    DiagnosticsOpenReport,
    ClockOpenCreate,
    ClockCloseCreate,
    ClockCreateFormInput(InputEvent),
    ClockCreateFocusNext,
    ClockCreateFocusPrevious,
    ClockCreateSetFocus(ui::ClockCreateDialogFocus),
    ClockCreateSelectField(usize),
    ClockCreateAdjust(usize, i8),
    ClockCreateAppend(char),
    ClockCreateBackspace,
    ClockCreateMoveCursor(i8),
    ClockCreateAlarm,
    ClockCreateCountdown,
    ClockSelectPrevious,
    ClockSelectNext,
    ClockSelectPageUp,
    ClockSelectPageDown,
    ClockSelectFirst,
    ClockSelectLast,
    ClockSelectEntry(u64),
    ClockActivateSelected,
    ClockManageEntry(u64),
    ClockDeleteEntry(u64),
    ClockToggleStrong(u64),
    ClockSnooze(u64),
    Hover(Option<ShellComponent>),
    Activate {
        target: ShellComponent,
        coordinates: CellPosition,
        click: ClickKind,
    },
    OpenContextMenu {
        target: Option<ShellComponent>,
        coordinates: CellPosition,
    },
    ClosePopup,
    CloseTimeSyncDialog,
    NotificationScrollMessage {
        delta: isize,
        page: bool,
    },
    NotificationNextAction,
    NotificationPreviousAction,
    NotificationActivateSelected,
    NotificationPanelAction(ui::NotificationPanelAction),
    NotificationMusicSeek(std::time::Duration),
    NotificationActivateAction(usize),
    NotificationCancel,
    CaptureOverlayInput,
    RefreshHitMap {
        width: u16,
        height: u16,
    },
    RecordInput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoutedTarget {
    Global,
    Component(ShellComponent),
    Modal(ShellComponent),
    Popup(ShellComponent),
    OutsidePopup,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutedEvent {
    pub input: InputEvent,
    pub target: RoutedTarget,
    pub command: ShellCommand,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShortcutScope {
    Global,
    Screen(ShellScreen),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyBinding {
    pub key: InputKey,
    pub modifiers: InputModifiers,
}

impl From<&KeyInput> for KeyBinding {
    fn from(input: &KeyInput) -> Self {
        Self {
            key: input.key.clone(),
            modifiers: input.modifiers,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellShortcut {
    pub scope: ShortcutScope,
    pub binding: KeyBinding,
    pub command: ShellCommand,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutConflict {
    pub scope: ShortcutScope,
    pub binding: KeyBinding,
    pub first: ShellCommand,
    pub second: ShellCommand,
}

pub type ShellAction = crate::host_state::SessionAction;

impl ShellCommand {
    pub(crate) fn is_overlay_cancel_or_close(&self) -> bool {
        matches!(
            self,
            Self::CancelExit
                | Self::LauncherCancelConfirmation
                | Self::EditorCancelClose
                | Self::EditorCancelOpen
                | Self::CancelWindowClose
                | Self::ExplorerRestoreCancel
                | Self::ExplorerConflictCancel
                | Self::ExplorerCancelOperation
                | Self::CancelExplorerInput
                | Self::DiagnosticsCancelRepair
                | Self::ClockCloseCreate
                | Self::ClosePopup
                | Self::CloseTimeSyncDialog
                | Self::NotificationCancel
        )
    }
}

impl From<workspace_protocol::SessionLifecycle> for ShellCommand {
    fn from(request: workspace_protocol::SessionLifecycle) -> Self {
        use workspace_protocol::SessionLifecycle;
        match request {
            SessionLifecycle::Shutdown => Self::ConfirmExit,
            SessionLifecycle::Reboot(None) => Self::Restart,
            SessionLifecycle::Reboot(Some(args)) => Self::RestartWithArguments(args),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellTerminalFlags {
    pub raw_mode: bool,
    pub alternate_screen: bool,
    pub mouse_capture: bool,
    pub cursor_restore_enabled: bool,
}

impl ShellTerminalFlags {
    pub(crate) const fn enabled() -> Self {
        Self {
            raw_mode: true,
            alternate_screen: true,
            mouse_capture: true,
            cursor_restore_enabled: true,
        }
    }
}

pub type ShellNotificationAction = crate::NotificationButton<ShellCommand>;
pub type ShellNotification = crate::ModalNotification<ShellCommand>;
pub type NotificationCenter = crate::BoundNotificationCenter<ShellCommand>;
pub(crate) type NotificationBindings = crate::ModalBindings<ShellCommand>;

impl crate::NotificationTarget for ShellCommand {
    fn destructive(&self) -> bool {
        if let Self::PageAction(_, command) = self {
            return command.destructive();
        }
        use ShellCommand::*;
        matches!(
            self,
            ExplorerConfirmDelete
                | ExplorerConfirmDumpTrash
                | ClockDeleteEntry(_)
                | DeleteLauncherWindow(_)
                | SettingsResetConfirmed(_)
                | SettingsRestoreDefaultsConfirmed
                | BrowserSettingConfirmed(_)
                | EditorDiscardAndClose
                | PageCloseCancelTasks(_)
                | ManagementDiscardForm(..)
                | PowerOff
                | Reboot
                | ConfirmWindowClose
                | ConfirmCommandLineClose(_)
                | ConfirmExit
                | RequestExit
                | Restart
                | RestartWithArguments(_)
        )
    }
}
