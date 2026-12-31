import type { JSX } from 'react'
import type { SettingsSectionId } from './SettingsSections'
import { AgentsPage } from './settings/AgentsPage'
import { AppearancePage } from './settings/AppearancePage'
import { ArchivePage } from './settings/ArchivePage'
import { BrowserPage } from './settings/BrowserPage'
import { ComputersPage } from './settings/ComputersPage'
import { KeyboardPage } from './settings/KeyboardPage'
import { LocalModelsPage } from './settings/LocalModelsPage'
import { PermissionsPage } from './settings/PermissionsPage'
import { ProgramsPage } from './settings/ProgramsPage'
import { SessionsPage } from './settings/SessionsPage'
import { SharingPage } from './settings/SharingPage'
import { TerminalPage } from './settings/TerminalPage'
import { UpdatesPage } from './settings/UpdatesPage'
import { WorkspacePage } from './settings/WorkspacePage'
import type { SettingsPaneProps } from './settings/data'
import { SpeechPage } from './SpeechPage'

type Page = (props: { data: SettingsPaneProps }) => JSX.Element

/** The pages drawn from the settings here. Plugins, Secrets and Pi settings are drawn from their own. */
const PAGES: Partial<Record<SettingsSectionId, Page>> = {
  appearance: AppearancePage,
  keyboard: KeyboardPage,
  speech: ({ data }) => (data.speech === undefined ? <AppearancePage data={data} /> : <SpeechPage {...data.speech} />),
  terminal: TerminalPage,
  browser: BrowserPage,
  sessions: SessionsPage,
  archive: ArchivePage,
  agents: AgentsPage,
  permissions: PermissionsPage,
  programs: ProgramsPage,
  // A host that says nothing of local models has no such page, unless it is only out of reach.
  'local-models': ({ data }) =>
    data.localModels === undefined && data.host?.unknown?.kind !== 'away' ? <ProgramsPage data={data} /> : <LocalModelsPage data={data} />,
  workspace: WorkspacePage,
  computers: ComputersPage,
  sharing: SharingPage,
  updates: UpdatesPage
}

export function SettingsPane(data: SettingsPaneProps): JSX.Element {
  const Page = PAGES[data.section] ?? AppearancePage
  return <Page data={data} />
}
