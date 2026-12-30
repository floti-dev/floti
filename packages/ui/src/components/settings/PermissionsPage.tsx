import { Fragment, type JSX } from 'react'
import { Group } from '../SettingsKit'
import { isUnknown, type SettingsPaneProps } from './data'
import { HostedPage } from './HostedPage'
import { drawerOf, hintOf, labelOf, SwitchRow, type SettingRow } from './rows'

export const PERMISSIONS_ROWS: readonly SettingRow[] = [
  permission('sessionMcp', 'data-settings-session-mcp', ({ sessionMcp, onSessionMcpChange }) => [sessionMcp, onSessionMcpChange]),
  permission('desktopMcp', 'data-settings-desktop-mcp', ({ desktopMcp, onDesktopMcpChange }) => [desktopMcp, onDesktopMcpChange]),
  permission('artifacts', 'data-settings-artifacts', ({ artifacts, onArtifactsChange }) => [artifacts, onArtifactsChange]),
  permission('browserMcp', 'data-settings-browser-mcp', ({ browserMcp, onBrowserMcpChange }) => [browserMcp, onBrowserMcpChange])
]

/**
 * Settings > Agents > Session permissions: which of Floti's tools the picked
 * computer's sessions get. Each is that computer's, enforced there for every
 * session it runs, whichever window started it.
 */
export function PermissionsPage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const draw = drawerOf(PERMISSIONS_ROWS, data)
  return (
    <HostedPage data={data} section="permissions">
      <Group name="permissions" title="Allow sessions to">
        {PERMISSIONS_ROWS.map((row) => (
          <Fragment key={row.id}>{draw(row.id)}</Fragment>
        ))}
      </Group>
      <p className="mt-3 text-secondary text-fg-muted">A profile can stop its sessions from starting agents.</p>
    </HostedPage>
  )
}

/** One thing the picked computer's sessions may do. */
function permission(
  key: 'sessionMcp' | 'desktopMcp' | 'artifacts' | 'browserMcp',
  mark: `data-${string}`,
  read: (data: SettingsPaneProps) => [on: boolean, set: (next: boolean) => void]
): SettingRow {
  const label = labelOf(key)
  return {
    id: key,
    keys: [key],
    page: 'permissions',
    group: 'Allow sessions to',
    label,
    draw: (data) => {
      const [on, set] = read(data)
      return <SwitchRow label={label} hint={hintOf(key, on)} mark={mark} on={on} unknown={isUnknown(data)} onChange={set} />
    }
  }
}
