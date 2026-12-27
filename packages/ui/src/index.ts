export { AppShell, type AppShellProps } from './components/AppShell'
export {
  BrowserEmpty,
  BrowserPane,
  browserPageBlank,
  BROWSER_WIDTHS,
  BROWSER_ZOOM,
  type BrowserPaneProps,
  type BrowserPaneState,
  type BrowserShareTarget
} from './components/BrowserPane'
export { BrowserOff, type BrowserOffProps } from './components/BrowserOff'
export { BrowserSuggestions, type BrowserSuggestionsProps } from './components/BrowserSuggestions'
export { Chip, type ChipProps, type ChipTone } from './components/Chip'
export { Button, buttonClass, type ButtonKind, type ButtonProps, type ButtonSize } from './components/Button'
export { Field, FIELD, FIELD_LABEL, Search, TextInput, type FieldProps, type SearchProps, type TextInputProps } from './components/Field'
export { IconButton, iconButtonClass, type IconButtonProps, type IconButtonSize } from './components/IconButton'
export { ListRow, rowClass, rowFill, type ListRowProps, type RowSize, type RowState } from './components/ListRow'
export { NoticeBar, type NoticeBarProps } from './components/NoticeBar'
export { SectionLabel, type SectionLabelProps } from './components/SectionLabel'
export { Segmented, type SegmentedOption, type SegmentedProps } from './components/Segmented'
export { HostMark, StateMark } from './components/StateMark'
export { Switch, type SwitchProps } from './components/Switch'
export { Tooltip } from './components/Tooltip'
export { EmptyState, type EmptyStateAction, type EmptyStateProps } from './components/EmptyState'
export { CommandPalette, commandScore, type CommandPaletteProps, type PaletteCommand } from './components/CommandPalette'
export { PluginIcon } from './components/PluginIcon'
export {
  PluginPage,
  PluginsPage,
  type PluginPageProps,
  type PluginsPageProps
} from './components/PluginSettings'
export {
  PluginSessionDialog,
  pluginSessionCommand,
  type PluginSessionDialogProps,
  type PluginSessionRunsOn
} from './components/PluginSessionDialog'
export {
  SecretDialog,
  SecretsPage,
  type SecretDialogProps,
  type SecretPluginChoice,
  type SecretsPageProps
} from './components/SecretsSettings'
export {
  ConsolePanel,
  type ConsoleEntry,
  type ConsoleFilter,
  type ConsolePanelProps
} from './components/ConsolePanel'
export { FindBar } from './components/FindBar'
export {
  CodeEditor,
  type CodeEditorHandle,
  type CodeEditorProps,
  type EditorStatus
} from './components/CodeEditor'
export { FilesEmpty, FilesRootPicker, FilesStatusNote, FilesTree, type FilesTreeProps } from './components/FilesTree'
export { FileActions, FileCrumb, FileView, type FileViewProps } from './components/FileView'
export {
  QuickOpenDialog,
  type QuickOpenAt,
  type QuickOpenDialogProps,
  type QuickOpenMode
} from './components/QuickOpenDialog'
export {
  ContentDocumentPane,
  type ArtifactConsoleEntry,
  type ContentDocumentPaneProps,
  type ContentMode
} from './components/ContentDocumentPane'
export { NewWorkspaceDialog, type NewWorkspaceDialogProps } from './components/NewWorkspaceDialog'
export {
  NewSessionDialog,
  type LaunchChoice,
  type LauncherHost,
  type NewSessionDialogProps
} from './components/NewSessionDialog'
export { SessionMenu, sessionBackends, type SessionMenuProps } from './components/SessionMenu'
export {
  SaveAsTemplateDialog,
  type SaveAsTemplateDialogProps
} from './components/SaveAsTemplateDialog'
export { TemplateManager, type TemplateManagerProps } from './components/TemplateManager'
export { Overlay, type OverlayProps } from './components/Overlay'
export {
  Menu,
  LAYER_FRAME,
  MENU_FRAME,
  MenuList,
  layerEntries,
  type MenuAnchor,
  type MenuEntry,
  type MenuListProps,
  type MenuProps
} from './components/Menu'
export type {
  LayerMenu,
  LayerMenuClosed,
  LayerMenuEntry,
  LayerRect,
  LayerSuggestions,
  MenuLayerHandle,
  MenuLayerPort,
  SuggestionsLayerHandle
} from './lib/menuLayer'
export {
  ConfirmSessionDialog,
  type ConfirmChild,
  type ConfirmSessionDialogProps
} from './components/ConfirmSessionDialog'
export { DeleteProfileDialog, type DeleteProfileDialogProps } from './components/DeleteProfileDialog'
export {
  AgentsStep,
  HostStep,
  TourStep,
  WelcomeStep,
  WorkspaceStep,
  WALKTHROUGH_STEP_COUNT,
  workspaceStepReady,
  type AgentsStepProps,
  type HostStepProps,
  type TourStepProps,
  type WalkthroughAgent,
  type WalkthroughQuit,
  type WelcomeStepProps,
  type WorkspaceChoice,
  type WorkspaceStepProps
} from './components/Walkthrough'
export {
  SettingsPane,
  updateOutcome,
  type AgentLimitSettings,
  type SettingsHostView,
  type SettingsPaneProps,
  type TerminalSettings,
  type UpdateOutcome,
  type UpdateOutcomeState,
  type UpdateView
} from './components/SettingsPane'
export {
  SETTINGS_SECTIONS,
  SettingsSections,
  pluginSection,
  settingsGroupOf,
  type SettingsGroup,
  type SettingsHostPick,
  type SettingsPluginLink,
  type SettingsSection,
  type SettingsSectionId,
  type SettingsSectionsProps
} from './components/SettingsSections'
export { AddHostDialog, type AddHostActions, type AddHostDialogProps } from './components/AddHostDialog'
export {
  HostsSettings,
  type HostInstallActions,
  type HostsSettingsProps,
  type SettingsHost
} from './components/HostsSettings'
export type { HostReach } from './components/HostReach'
export type { HostSharing } from './components/HostSharing'
export {
  DevicesSettings,
  type DevicesSettingsProps,
  type SettingsAttachedDevice,
  type SettingsDevicesHost,
  type SettingsPhone
} from './components/DevicesSettings'
export { AddPhoneDialog, type AddPhoneDialogProps } from './components/AddPhoneDialog'
export { VersionBanner, type VersionBannerProps } from './components/VersionBanner'
export { agentBanner, type AgentBannerKind } from './lib/agentBanner'
export { OwnDataBanner, type OwnDataBannerProps } from './components/OwnDataBanner'
export { HostLostBanner, type HostLostBannerProps } from './components/HostLostBanner'
export { HostNotice, type HostNoticeProps, type HostNoticeState } from './components/HostNotice'
export { HostSwitch, type HostChoice, type HostChoiceHost, type HostSwitchProps } from './components/HostSwitch'
export { ShellLostBar, type ShellLostBarProps } from './components/ShellLostBar'
export { GitChip, type GitChipProps } from './components/GitChip'
export { InventoryChips, type InventoryChipsProps } from './components/InventoryChips'
export {
  ProfileEditor,
  type ProfileEditorProps,
  type ProfilePrediction
} from './components/ProfileEditor'
export { ProfileList, type ProfileListHost, type ProfileListProps } from './components/ProfileList'
export { ProjectPane, type ProjectPaneProps } from './components/ProjectPane'
export {
  ProjectRow,
  SessionRow,
  type ProjectRowProps,
  type SessionRowProps
} from './components/ProjectRow'
export {
  PaneActions,
  PaneCrumb,
  PaneGroup,
  paneName,
  type CrumbChip,
  type CrumbParent,
  type CrumbTag,
  type CrumbTone,
  type PaneCrumbProps,
  type PaneGroupProps
} from './components/PaneGroup'
export { ChildMarkIcon, type ChildMarkView } from './components/ChildMark'
export { AwayList, type AwayListProps, type AwayRowView, type AwayTone } from './components/AwayList'
export { LimitNotice, type LimitNoticeProps } from './components/LimitNotice'
export { NeedsYouToast, type NeedsYouToastProps } from './components/NeedsYouToast'
export type { ServerLinksProps } from './components/ServerLinks'
export { ChildPeek, type ChildPeekProps, type PeekScreenRoom, type PeekTone } from './components/ChildPeek'
export {
  ChildHeader,
  FAMILY_HEADER_PX,
  FamilyCard,
  FamilyFrame,
  FamilyKids,
  ReportNote,
  type ChildHeaderProps,
  type ChildHeaderShape,
  type FamilyFrameProps,
  type FamilyKidsProps,
  type ReportNoteProps
} from './components/FamilyView'
export { PaneDrop, type PaneDropProps } from './components/PaneDrop'
export { PaneGrid, type PaneGridProps } from './components/PaneGrid'
export {
  PANE_MIN_HEIGHT,
  PANE_MIN_WIDTH,
  PANES_MOVED_EVENT,
  type PaneDropZone
} from './lib/paneGeometry'
export { Rail, RAIL_ICON, type RailItem, type RailProps } from './components/Rail'
export {
  SessionTree,
  sessionTreeHostProps,
  type SessionTreeHostProps,
  type SessionTreeProps,
  type TreeHost,
  type TreeHostActions,
  type TreeHostFailure,
  type LocalStartupStep,
  type TreeHostPhase,
  type TreeNotice,
  type TreeNoticeActions,
  type TreeReveal,
  type TreeSession
} from './components/SessionTree'
export {
  SessionEndedBar,
  formatDuration,
  type SessionEndedBarProps,
  type SessionLost,
  type SessionResume
} from './components/SessionEndedBar'
export {
  HistoryPalette,
  type HistoryAnswer,
  type HistoryListKind,
  type HistoryPaletteProps,
  type StoppedGroup
} from './components/HistoryPalette'
export { ArtifactGrid, type ArtifactGridProps, type GridArtifact } from './components/ArtifactGrid'
export { ArtifactView, type ArtifactPage, type ArtifactViewProps } from './components/ArtifactView'
export { ConversationTab, type ConversationFamily, type ConversationTabProps } from './components/ConversationTab'
export { KeyButton } from './components/KeyButton'
export { agentGone, historySpan, type HistoryRunning } from './lib/historyPalette'
export { AgentTag, type AgentTagProps } from './components/AgentTag'
export {
  SessionsPane,
  type SessionsPaneHost,
  type SessionsPaneProps,
  type SessionsPaneRemoteSession
} from './components/SessionsPane'
export { Sidebar, SidebarAction, type SidebarProps } from './components/Sidebar'
export {
  StartupSteps,
  StartupWaiting,
  startupView,
  startupTreeStep,
  LONG_STEP_MS,
  type StartupStep,
  type StartupStepsProps,
  type StartupView,
  type StartupWaitingProps
} from './components/StartupSteps'
export { StatusBar, type StatusBarProps, type StatusHostItem, type StatusPluginItem } from './components/StatusBar'
export { TabBar, type Tab, type TabBarProps, type TabIndicator } from './components/TabBar'
export { SESSION_STATE_LABEL, type SessionState } from './lib/sessionstate'
export { placePopup, POPUP_MARGIN, type PopupAnchor } from './lib/popup'
export {
  BROWSER_PAGE_MIME,
  BrowserPages,
  type BrowserPage,
  type BrowserPagesProps
} from './components/BrowserPages'
export {
  PLUGIN_PAGE_MIME,
  PluginPages,
  type PluginPageTab,
  type PluginPagesProps
} from './components/PluginPages'
export { TitleBar } from './components/TitleBar'
export {
  RestorePane,
  RestoreUnreadPane,
  RestoreWaitingPane,
  type RestorePaneProps,
  type RestorePick,
  type RestoreUnreadPaneProps,
  type RestoreWaitingPaneProps
} from './components/RestorePane'
export { WelcomePane, type WelcomePaneProps } from './components/WelcomePane'
export * from './components/icons'
export { cn } from './lib/cn'
export {
  COPIED_SHOWN_MS,
  COPY_REFUSED,
  copyPathLabel,
  PASTE_REFUSED,
  REFUSED_SHOWN_MS,
  useCopyFeedback,
  type CopyState
} from './lib/copyFeedback'
// Whether a dialog is up, for anything that has to get out of its way - the
// browser pane's `WebContentsView` first. `Overlay` is the only writer.
export { overlayMounted, overlayOpen, subscribeOverlay, useOverlayOpen } from './lib/overlay'
// The same for what floats without being modal, by where it is.
export { floatAt, floatsOver, subscribeFloating, type Box, type Floating } from './lib/floating'
export { parkFrame, placeFrame } from './lib/frameParking'
export { artifactFrameUrl, disposeArtifactFrames } from './lib/artifactFrames'
export {
  fileManagerName,
  hasPrimaryModifier,
  hostOs,
  isMac,
  showInFileManager,
  shortcutLabel,
  type HostOs,
  type ModifierState,
  type PlatformSource,
  type ShortcutLabelOptions
} from './lib/platform'
export { formatAge, formatBytes, formatMoment } from './lib/time'
export { AgentList, NewAgentButton, type AgentListProps, type NewAgentButtonProps } from './components/AgentList'
export { AgentPage, type AgentPageProps, type AgentExternalChange } from './components/AgentPage'
export { UndoToast, type UndoToastProps } from './components/UndoToast'
export * from './components/panels'
export { PROJECT_KIND_ICON } from './lib/projectIcons'
export { FOCUS_RING_ROOM } from './components/PaneGroup'
