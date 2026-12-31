export { AppShell, type AppShellProps } from './components/AppShell'
export {
  BrowserPane,
  browserPageBlank,
  BROWSER_WIDTHS,
  BROWSER_ZOOM,
  type BrowserPaneProps,
  type PageHole,
  type BrowserPaneState,
  type BrowserShareTarget
} from './components/BrowserPane'
export { BrowserOff, type BrowserOffProps } from './components/BrowserOff'
export { BrowserSuggestions, type BrowserSuggestionsProps } from './components/BrowserSuggestions'
export { Chip, type ChipProps, type ChipTone } from './components/Chip'
export { Button, buttonClass, type ButtonKind, type ButtonProps, type ButtonSize } from './components/Button'
export { Field, FIELD, FIELD_LABEL, Search, TextInput, type FieldProps, type SearchProps, type TextInputProps } from './components/Field'
export { IconButton, iconButtonClass, type IconButtonProps, type IconButtonSize } from './components/IconButton'
export { ModelPicker, ModelsPicker, type ModelPickerProps, type ModelsPickerProps } from './components/ModelPicker'
export { ListRow, rowClass, rowFill, type ListRowProps, type RowSize, type RowState } from './components/ListRow'
export { NoticeBar, type NoticeBarProps } from './components/NoticeBar'
export { SectionLabel, type SectionLabelProps } from './components/SectionLabel'
export { Segmented, type SegmentedOption, type SegmentedProps } from './components/Segmented'
export { HostMark, StateMark } from './components/StateMark'
export { Switch, type SwitchProps } from './components/Switch'
export { TalkMic, TalkWave, type TalkActs, type TalkPartProps, type TalkView } from './components/speech'
export { Tooltip } from './components/Tooltip'
export { EmptyState, type EmptyStateAction, type EmptyStateProps } from './components/EmptyState'
export { CommandPalette, commandScore, type CommandPaletteProps, type PaletteCommand } from './components/CommandPalette'
export { PluginIcon } from './components/PluginIcon'
export { keysBeside } from './components/PanelKeySetting'
export { SpeechPage, type SpeechPageProps, type SpeechPartOf, type SpeechStands } from './components/SpeechPage'
export { PiPage, type PiPageProps } from './components/PiSettings'
export type { LocalModelsData } from './components/settings/localModelsData'
export { LocalModelsContext, type PickerLocalModels } from './components/LocalModelsContext'
export { ModelProvidersContext, type PickerProviders } from './components/ModelProvidersContext'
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
export { FilesStatusNote, FilesTree, type FilesTreeProps } from './components/FilesTree'
export { FileView, type FileViewProps } from './components/FileView'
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
export type { NoteStart } from './components/LinkCard'
export type { LinkPlace } from './components/MarkdownBody'
export { NewWorkspaceDialog, type NewWorkspaceDialogProps } from './components/NewWorkspaceDialog'
export {
  NewSessionDialog,
  type LaunchChoice,
  type LauncherHost,
  type NewSessionDialogProps
} from './components/NewSessionDialog'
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
export { SettingsPane } from './components/SettingsPane'
export { updateOutcome, type UpdateOutcome, type UpdateOutcomeState } from './components/settings/UpdatesPage'
export type {
  AgentLimitSettings,
  SettingsHostView,
  SettingsPaneProps,
  TerminalSettings,
  UpdateView
} from './components/settings/data'
export {
  SETTINGS_SECTIONS,
  SettingsSections,
  pluginSection,
  settingsPageOf,
  settingsSection,
  settingsSectionNamed,
  type SettingsGroup,
  type SettingsSection,
  type SettingsSectionId,
  type SettingsSectionsProps
} from './components/SettingsSections'
export { AddHostDialog, type AddHostActions, type AddHostDialogProps } from './components/AddHostDialog'
export type { HostInstallActions, SettingsHost } from './components/settings/HostInstall'
export type { HostReach } from './components/settings/reach'
export type { HostSharing } from './components/settings/SharingPage'
export type {
  DevicesSettingsProps,
  SettingsAttachedDevice,
  SettingsDevicesHost,
  SettingsPhone
} from './components/settings/devices'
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
export { ChildMarkIcon, type ChildMarkView } from './components/ChildMark'
export { ReportNote, type ReportNoteProps } from './components/ReportNote'
export { AwayList, type AwayListProps, type AwayRowView, type AwayTone } from './components/AwayList'
export type { LauncherProjectActions } from './components/LauncherProjects'
export { LimitNotice, type LimitNoticeProps } from './components/LimitNotice'
export { HistoryToast, type HistoryToastProps } from './components/HistoryToast'
export { NeedsYou, type NeedsYouProps } from './components/NeedsYou'
export { NeedsYouToast, type NeedsYouToastProps } from './components/NeedsYouToast'
export { PaneGrid, type PaneGridProps } from './components/PaneGrid'
export {
  minExtent,
  nudged,
  PANE_MIN_HEIGHT,
  PANE_MIN_WIDTH,
  STRIP_HEIGHT,
  PANES_MOVED_EVENT
} from './lib/paneGeometry'
export { Rail, RAIL_ICON, type RailItem, type RailProps } from './components/Rail'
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
export { ArtifactSharing, type ArtifactSharingProps } from './components/ArtifactSharing'
export { ArtifactView, type ArtifactPage, type ArtifactViewProps } from './components/ArtifactView'
export { ConversationReader, type ConversationFamily, type ConversationReaderProps } from './components/ConversationReader'
export { KeyButton } from './components/KeyButton'
export { agentGone, historySpan, type HistoryRunning } from './lib/historyPalette'
export { AgentTag, type AgentTagProps } from './components/AgentTag'
export { SessionDetails, type SessionDetailsProps, type SessionPortForwards } from './components/SessionDetails'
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
export { SESSION_STATE_LABEL, type SessionState } from './lib/sessionstate'
export { placePopup, POPUP_MARGIN, type PopupAnchor } from './lib/popup'
export { TitleBar, type TitleBarProps } from './components/TitleBar'
export { focusSettingsSearch, SettingsFrame, type SettingsFrameProps } from './components/SettingsFrame'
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
export { InWindow, isElement, isHTMLElement, useOwnWindow, windowOf, type OwnWindow } from './lib/ownWindow'
export { overlayMounted, overlayOpen, subscribeOverlay, useOverlayOpen } from './lib/overlay'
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
export { Facts, type Fact, type FactsProps } from './components/Facts'
export * from './components/chat'
export { LineToast, type LineToastProps } from './components/LineToast'
export { UndoToast, type UndoToastProps } from './components/UndoToast'
export * from './components/panels'
export * from './components/sessionList'
export { PROJECT_KIND_ICON } from './lib/projectIcons'
export { FOCUS_RING_ROOM } from './lib/focusRing'
