import type { JSX } from 'react'
import { backendName, type AgentSetup, NOTIFY_LEVEL_LABELS, NOTIFY_LEVELS, SESSION_VIEW_LABELS, SESSION_VIEWS } from '@floti/core/types'
import { Segmented } from '../Segmented'
import { Action, Group, Row, Select } from '../SettingsKit'
import { Switch } from '../Switch'
import type { SettingsPaneProps } from './data'
import { labelOf, hintOf, drawerOf, type SettingRow } from './rows'

export const SESSIONS_ROWS: readonly SettingRow[] = [
  {
    id: 'defaultBackend',
    keys: ['defaultBackend'],
    page: 'sessions',
    group: 'Sessions',
    label: labelOf('defaultBackend'),
    draw: ({ agents, defaultBackend, onDefaultBackendChange }) => (
      <Row label={labelOf('defaultBackend')} hint={hintOf('defaultBackend')}>
        <Select
          value={defaultBackend}
          label={labelOf('defaultBackend')}
          data-settings-default-backend={defaultBackend}
          onChange={onDefaultBackendChange}
        >
          {defaultBackendChoices(agents, defaultBackend).map((choice) => (
            <option key={choice.id} value={choice.id}>
              {choice.label}
            </option>
          ))}
        </Select>
      </Row>
    )
  },
  {
    id: 'newSessionView',
    keys: ['newSessionView'],
    page: 'sessions',
    group: 'Sessions',
    label: labelOf('newSessionView'),
    draw: ({ newSessionView, onNewSessionViewChange }) => {
      if (newSessionView === undefined || onNewSessionViewChange === undefined) return null
      return (
        <Row label={labelOf('newSessionView')} hint={hintOf('newSessionView')}>
          <Segmented
            label={labelOf('newSessionView')}
            mark="data-settings-new-session-view"
            options={SESSION_VIEWS.map((view) => ({ id: view, name: SESSION_VIEW_LABELS[view] }))}
            chosen={newSessionView}
            onChoose={onNewSessionViewChange}
          />
        </Row>
      )
    }
  },
  {
    id: 'notifyDefault',
    keys: ['notifyDefault'],
    page: 'sessions',
    group: 'Sessions',
    label: labelOf('notifyDefault'),
    draw: ({ notifyDefault, onNotifyDefaultChange }) => (
      <Row label={labelOf('notifyDefault')} hint={hintOf('notifyDefault')}>
        <Select
          value={notifyDefault}
          label={labelOf('notifyDefault')}
          data-settings-notify-default={notifyDefault}
          onChange={(value) => onNotifyDefaultChange(NOTIFY_LEVELS.find((level) => level === value) ?? notifyDefault)}
        >
          {NOTIFY_LEVELS.map((level) => (
            <option key={level} value={level}>
              {NOTIFY_LEVEL_LABELS[level]}
            </option>
          ))}
        </Select>
      </Row>
    )
  },
  {
    id: 'notifyFromComputer',
    keys: ['notifyFromComputer'],
    page: 'sessions',
    group: 'Sessions',
    label: labelOf('notifyFromComputer'),
    draw: ({ notifyFromComputer, onNotifyFromComputerChange }) => (
      <Row label={labelOf('notifyFromComputer')} hint={hintOf('notifyFromComputer')}>
        <span data-settings-notify-from-computer={String(notifyFromComputer)}>
          <Switch
            on={notifyFromComputer}
            onChange={onNotifyFromComputerChange}
            label={labelOf('notifyFromComputer')}
          />
        </span>
      </Row>
    )
  },
  {
    id: 'restoreWithoutAsking',
    keys: ['restoreWithoutAsking'],
    page: 'sessions',
    group: 'Sessions',
    label: labelOf('restoreWithoutAsking'),
    draw: ({ restoreWithoutAsking: restore, onRestoreWithoutAskingChange: onRestoreChange }) => (
      <Row label={labelOf('restoreWithoutAsking')} hint={hintOf('restoreWithoutAsking', restore)}>
        <span data-settings-restore-without-asking={String(restore)}>
          <Switch
            on={restore}
            onChange={onRestoreChange}
            label={labelOf('restoreWithoutAsking')}
          />
        </span>
      </Row>
    )
  },
  {
    id: 'quitSessions',
    keys: ['quitSessions'],
    page: 'sessions',
    group: 'Sessions',
    label: labelOf('quitSessions'),
    draw: ({ quitSessions: quit, onQuitSessionsChange: onQuitChange }) => (
      <Row label={labelOf('quitSessions')} hint={hintOf('quitSessions', quit)}>
        <Select
          value={quit}
          label={labelOf('quitSessions')}
          data-settings-quit-sessions={quit}
          onChange={(value) => onQuitChange(value === 'keep' ? 'keep' : 'end')}
        >
          <option value="end">End sessions started from this PC</option>
          <option value="keep">Keep sessions running</option>
        </Select>
      </Row>
    )
  }
]

/**
 * What this desktop does with the sessions it starts: after a crash
 * and when it quits; and this PC's host, which they run in.
 * Its first three rows, the default agent CLI and the phone's notifications,
 * are the shown host's own.
 */
export function SessionsPage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const { onStopHost, hostLogFile } = data
  const draw = drawerOf(SESSIONS_ROWS, data)
  return (
    <Group name="sessions" title="Sessions">
      {draw('defaultBackend')}
      {draw('newSessionView')}
      {draw('notifyDefault')}
      {draw('notifyFromComputer')}
      {draw('restoreWithoutAsking')}
      {/* Only this PC's host: the one a desktop runs its sessions in. */}
      {draw('quitSessions')}
      <Row label="This PC’s host">
        <Action data-settings-stop-host onClick={onStopHost}>
          Stop host
        </Action>
      </Row>
      {hostLogFile !== null && (
        <Row
          label="Log file"
          hint="Holds no keys, code, prompts or session output."
        >
          <span
            data-settings-host-log
            className="block max-w-[22rem] truncate font-mono text-meta text-fg-muted select-text"
            title={hostLogFile}
          >
            {hostLogFile}
          </span>
        </Row>
      )}
    </Group>
  )
}

/**
 * The Default agent CLI picker's rows: the agent CLIs installed on the host,
 * in its order, and the one chosen where the host does not have it, said so,
 * since the launchers then start on the first installed. Before the host's
 * agents are read, the one chosen alone.
 */
export function defaultBackendChoices(
  agents: readonly AgentSetup[] | null,
  chosen: string
): { id: string; label: string }[] {
  const installed = (agents ?? []).filter((agent) => agent.installed).map((agent) => ({ id: agent.id, label: agent.name }))
  if (installed.some((choice) => choice.id === chosen)) return installed
  const name = agents?.find((agent) => agent.id === chosen)?.name ?? backendName(chosen)
  return [...installed, { id: chosen, label: agents === null ? name : `${name} (not installed)` }]
}
