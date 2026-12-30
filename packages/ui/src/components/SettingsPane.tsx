import type { JSX } from 'react'
import { DevicesSettings } from './DevicesSettings'
import { HostsSettings } from './HostsSettings'
import { Action, HostLine, ReachNotice, SettingsPage } from './SettingsKit'
import { SETTINGS_SECTIONS, type SettingsSectionId } from './SettingsSections'
import { PlusIcon } from './icons'
import { AgentsPage } from './settings/AgentsPage'
import { AppearancePage } from './settings/AppearancePage'
import { ArchivePage } from './settings/ArchivePage'
import { BrowserPage } from './settings/BrowserPage'
import { FilesPage } from './settings/FilesPage'
import { GeneralPage } from './settings/GeneralPage'
import { ProgramsPage } from './settings/ProgramsPage'
import { SessionsPage } from './settings/SessionsPage'
import { TerminalPage } from './settings/TerminalPage'
import { ToolsPage } from './settings/ToolsPage'
import { UpdatesPage } from './settings/UpdatesPage'
import { WorkspacePage } from './settings/WorkspacePage'
import { THIS_PC, type SettingsPaneProps } from './settings/data'

type Page = (props: { data: SettingsPaneProps }) => JSX.Element

/** The sections drawn here. Speech, Plugins, Secrets and Pi are pages of their own. */
const PAGES: Partial<Record<SettingsSectionId, Page>> = {
  general: GeneralPage,
  appearance: AppearancePage,
  terminal: TerminalPage,
  sessions: SessionsPage,
  browser: BrowserPage,
  files: FilesPage,
  hosts: HostsPage,
  devices: ({ data }) => <DevicesSettings {...data.devices} />,
  programs: ProgramsPage,
  tools: ToolsPage,
  agents: AgentsPage,
  workspace: WorkspacePage,
  archive: ArchivePage,
  updates: UpdatesPage
}

export function SettingsPane(data: SettingsPaneProps): JSX.Element {
  const { section, host = THIS_PC, onShowSection } = data
  const meta = SETTINGS_SECTIONS.find((entry) => entry.id === section) ?? SETTINGS_SECTIONS[0]!
  const onHost = meta.group === 'host'
  // These hold more than one group each and keep their headings; every other
  // section is one group, whose title is the page's and whose hint is the line
  // under it.
  const sole = !['general', 'workspace', 'agents', 'programs', 'browser'].includes(section)

  const Page = PAGES[section]

  return (
    <SettingsPage
      data-settings-section={section}
      data-settings-host={onHost ? host.name : undefined}
      title={meta.label}
      onHost={onHost ? <HostLine name={host.name} /> : undefined}
      hint={meta.hint}
      sole={sole}
      aside={
        // With no host, the empty page offers it in its own place.
        section === 'hosts' && data.hosts.length > 0 ? (
          <Action data-settings-add-host onClick={data.onAddHost}>
            <span className="flex items-center gap-1.5">
              <PlusIcon width={12} height={12} />
              Add a host…
            </span>
          </Action>
        ) : undefined
      }
    >
      {onHost && host.unknown?.kind === 'away' && (
        <ReachNotice
          name={host.name}
          onShowHosts={onShowSection === undefined ? undefined : () => onShowSection('hosts')}
        />
      )}

      {Page !== undefined && <Page data={data} />}
    </SettingsPage>
  )
}

function HostsPage({ data }: { data: SettingsPaneProps }): JSX.Element {
  return (
    <HostsSettings
      hosts={data.hosts}
      onAdd={data.onAddHost}
      onRemove={data.onRemoveHost}
      onQuitChange={data.onHostQuitChange}
      install={data.hostInstall}
      onInstalled={data.onHostInstalled}
      updateRequest={data.hostUpdateRequest ?? null}
      onReconnect={data.onReconnectHost}
      localHost={data.localHost ?? null}
      localReach={data.localReach}
      localSharing={data.localSharing}
    />
  )
}
