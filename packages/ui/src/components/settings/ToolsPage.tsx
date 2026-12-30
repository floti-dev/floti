import { Fragment, type JSX } from 'react'
import { Checkbox } from '../Checkbox'
import { CheckRow, Group, UnknownCheckRow } from '../SettingsKit'
import { isUnknown, THIS_PC, type SettingsPaneProps } from './data'
import { labelOf, dataHook, type SettingRow } from './rows'

export const TOOLS_ROWS: readonly SettingRow[] = [
  toolRow('sessionMcp', 'data-settings-session-mcp', ({ sessionMcp, onSessionMcpChange }) => [sessionMcp, onSessionMcpChange], (on, name) =>
    on
    ? `Sessions can list every session running on ${name}: its name, its directory, whether it is busy or waiting on you, and read its conversation.`
    : `Off on ${name}. Sessions started there get no floti-sessions tools and give themselves no titles.`
  ),
  toolRow('desktopMcp', 'data-settings-desktop-mcp', ({ desktopMcp, onDesktopMcpChange }) => [desktopMcp, onDesktopMcpChange], (on, name) =>
    on
    ? `Sessions on ${name} can open views, read and change settings, and run diagnostics in a connected window.`
    : `Sessions on ${name} cannot open views or change settings.`
  ),
  toolRow('artifacts', 'data-settings-artifacts', ({ artifacts, onArtifactsChange }) => [artifacts, onArtifactsChange], (on, name) =>
    on
    ? `Sessions can publish pages ${name} keeps, and find, read and change them.`
    : `Sessions on ${name} cannot publish pages or read the ones it keeps.`
  ),
  toolRow('browserMcp', 'data-settings-browser-mcp', ({ browserMcp, onBrowserMcpChange }) => [browserMcp, onBrowserMcpChange], (on, name) =>
    on
    ? `Sessions on ${name} can open pages in the browser of a connected window, and use a page of yours once you share it.`
    : `Sessions on ${name} cannot use the browser tools.`
  ),
  toolRow('sessionAgents', 'data-settings-session-agents', ({ sessionAgents, onSessionAgentsChange }) => [sessionAgents, onSessionAgentsChange], (on, name) =>
    on
    ? `Sessions on ${name} can start other agents, within the limits under Agents. A profile can turn this off for its sessions.`
    : `Sessions on ${name} cannot start other agents, whichever window started them.`
  )
]

/**
 * Which of Floti's tools the picked host's sessions get. Each is that host's,
 * enforced there for every session it runs, whichever window started it; a
 * session on it that turns one off with `desktop_set` changes this value.
 */
export function ToolsPage({ data }: { data: SettingsPaneProps }): JSX.Element {
  return (
    <Group name="tools" title="Tools">
      {TOOLS_ROWS.map((row) => (
        <Fragment key={row.id}>{row.draw?.(data)}</Fragment>
      ))}
    </Group>
  )
}

/** One of Floti's tools, for the sessions of the picked host. */
function toolRow(
  key: 'sessionMcp' | 'desktopMcp' | 'artifacts' | 'browserMcp' | 'sessionAgents',
  mark: string,
  read: (data: SettingsPaneProps) => [on: boolean, set: (next: boolean) => void],
  hint: (on: boolean, name: string) => string
): SettingRow {
  const label = labelOf(key)
  return {
    id: key,
    keys: [key],
    page: 'tools',
    group: 'Tools',
    label,
    draw: (data) => {
      if (isUnknown(data)) return <UnknownCheckRow label={label} />
      const [on, set] = read(data)
      return (
        <CheckRow label={label} hint={hint(on, (data.host ?? THIS_PC).name)}>
          <span {...dataHook(mark, String(on))}>
            <Checkbox checked={on} onChange={() => set(!on)} label={label} />
          </span>
        </CheckRow>
      )
    }
  }
}
