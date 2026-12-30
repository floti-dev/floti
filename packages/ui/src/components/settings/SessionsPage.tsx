import type { JSX } from 'react'
import {
  backendName,
  NOTIFY_LEVEL_LABELS,
  NOTIFY_LEVELS,
  SESSION_VIEW_LABELS,
  SESSION_VIEWS,
  type AgentSetup,
  type QuitSessions
} from '@floti/core/types'
import { Button } from '../Button'
import { BackendIcon, ChatIcon, HistoryIcon, MonitorIcon, PhoneIcon, TerminalIcon } from '../icons'
import { Segmented } from '../Segmented'
import { Group, Row, Select, UnknownValue } from '../SettingsKit'
import { archiveSize } from './ArchivePage'
import { isUnknown, type SettingsPaneProps } from './data'
import { HostedPage } from './HostedPage'
import { labelOf, hintOf, drawerOf, SwitchRow, type SettingRow } from './rows'

const QUITS: readonly { id: QuitSessions; name: string }[] = [
  { id: 'keep', name: 'Keep running' },
  { id: 'end', name: 'End sessions' }
]

/** More programs than this are a list rather than side by side. */
const SEGMENTS_MOST = 4

export const SESSIONS_ROWS: readonly SettingRow[] = [
  {
    id: 'defaultBackend',
    keys: ['defaultBackend'],
    page: 'sessions',
    group: 'Sessions',
    label: labelOf('defaultBackend'),
    names: ['default agent', 'backend', 'Claude Code', 'Codex'],
    draw: (data) => {
      const { agents, defaultBackend, onDefaultBackendChange } = data
      const choices = defaultBackendChoices(agents, defaultBackend)
      return (
        <Row label={labelOf('defaultBackend')} hint={hintOf('defaultBackend')}>
          {isUnknown(data) ? (
            <UnknownValue />
          ) : choices.length <= SEGMENTS_MOST ? (
            <Segmented
              label={labelOf('defaultBackend')}
              mark="data-settings-default-backend"
              className="flex-wrap justify-end"
              options={choices.map(({ id, label }) => ({ id, name: label, mark: <BackendIcon backend={id} width={16} height={16} /> }))}
              chosen={defaultBackend}
              onChoose={onDefaultBackendChange}
            />
          ) : (
            <Select
              value={defaultBackend}
              label={labelOf('defaultBackend')}
              data-settings-default-backend={defaultBackend}
              onChange={onDefaultBackendChange}
            >
              {choices.map((choice) => (
                <option key={choice.id} value={choice.id}>
                  {choice.label}
                </option>
              ))}
            </Select>
          )}
        </Row>
      )
    }
  },
  {
    id: 'quitSessions',
    keys: ['quitSessions'],
    page: 'sessions',
    group: 'Sessions',
    label: labelOf('quitSessions'),
    names: ['When you quit Floti', 'End sessions started from this PC', 'Keep sessions running', 'close'],
    // Kept on this device for each computer, so it is known while that one is away.
    draw: ({ quitSessions, onQuitSessionsChange }) => (
      <Row label={labelOf('quitSessions')} hint={hintOf('quitSessions', quitSessions)}>
        <Segmented label={labelOf('quitSessions')} mark="data-settings-quit-sessions" options={QUITS} chosen={quitSessions} onChoose={onQuitSessionsChange} />
      </Row>
    )
  },
  {
    id: 'archive',
    keys: [],
    page: 'sessions',
    group: 'Sessions',
    label: 'Session archive',
    names: ['Archive', 'saved conversations', 'history'],
    icon: HistoryIcon,
    opens: 'archive',
    draw: (data) => (
      <Row label="Session archive">
        {isUnknown(data) ? (
          <UnknownValue />
        ) : (
          <span data-settings-archive-used className="font-mono text-code text-fg">
            {data.archiveStats === null ? 'Loading…' : `${archiveSize(data.archiveStats.storedBytes)} of ${archiveSize(data.transcriptArchiveMaxBytes)}`}
          </span>
        )}
        <Button
          kind="quiet"
          className="-mr-2"
          data-settings-open="archive"
          aria-label="Manage session archive"
          icon={<HistoryIcon width={14} height={14} />}
          onClick={() => data.onShowSection?.('archive')}
        >
          Manage
        </Button>
      </Row>
    )
  },
  {
    id: 'notifyDefault',
    icon: PhoneIcon,
    keys: ['notifyDefault'],
    page: 'sessions',
    group: 'Phone notifications',
    label: labelOf('notifyDefault'),
    names: ['Phone notifications', 'phone alerts'],
    draw: (data) => (
      <Row label={labelOf('notifyDefault')} hint={hintOf('notifyDefault')}>
        {isUnknown(data) ? (
          <UnknownValue />
        ) : (
          <Segmented
            label={labelOf('notifyDefault')}
            mark="data-settings-notify-default"
            options={NOTIFY_LEVELS.map((id) => ({ id, name: NOTIFY_LEVEL_LABELS[id] }))}
            chosen={data.notifyDefault}
            onChoose={data.onNotifyDefaultChange}
          />
        )}
      </Row>
    )
  },
  {
    id: 'notifyFromComputer',
    icon: MonitorIcon,
    keys: ['notifyFromComputer'],
    page: 'sessions',
    group: 'Phone notifications',
    label: labelOf('notifyFromComputer'),
    names: ['phone alerts', 'quiet', 'notifications'],
    draw: (data) => (
      <SwitchRow
        label={labelOf('notifyFromComputer')}
        hint={hintOf('notifyFromComputer')}
        mark="data-settings-notify-from-computer"
        on={data.notifyFromComputer}
        unknown={isUnknown(data)}
        onChange={data.onNotifyFromComputerChange}
      />
    )
  },
  {
    id: 'newSessionView',
    keys: ['newSessionView'],
    page: 'sessions',
    group: 'On this device',
    label: labelOf('newSessionView'),
    names: ['New sessions open in', 'chat', 'terminal'],
    draw: ({ newSessionView, onNewSessionViewChange }) => {
      if (newSessionView === undefined || onNewSessionViewChange === undefined) return null
      return (
        <Row label={labelOf('newSessionView')} hint={hintOf('newSessionView')}>
          <Segmented
            label={labelOf('newSessionView')}
            mark="data-settings-new-session-view"
            options={SESSION_VIEWS.map((id) => ({
              id,
              name: SESSION_VIEW_LABELS[id],
              mark: id === 'chat' ? <ChatIcon width={14} height={14} /> : <TerminalIcon width={14} height={14} />
            }))}
            chosen={newSessionView}
            onChoose={onNewSessionViewChange}
          />
        </Row>
      )
    }
  },
  {
    id: 'restoreWithoutAsking',
    keys: ['restoreWithoutAsking'],
    page: 'sessions',
    group: 'On this device',
    label: labelOf('restoreWithoutAsking'),
    names: ['Resume sessions after a crash without asking', 'restore', 'reopen'],
    draw: ({ restoreWithoutAsking, onRestoreWithoutAskingChange }) => (
      <Row label={labelOf('restoreWithoutAsking')} hint={hintOf('restoreWithoutAsking')}>
        <Segmented
          label={labelOf('restoreWithoutAsking')}
          mark="data-settings-restore"
          options={[
            { id: 'ask', name: 'Ask which to reopen' },
            { id: 'all', name: 'Resume all' }
          ]}
          chosen={restoreWithoutAsking ? 'all' : 'ask'}
          onChoose={(id) => onRestoreWithoutAskingChange(id === 'all')}
        />
      </Row>
    )
  }
]

/** Settings > Sessions: what the picked computer's start on and tell a phone, and what this device does with its own. */
export function SessionsPage({ data }: { data: SettingsPaneProps }): JSX.Element {
  const { onShowSection } = data
  const draw = drawerOf(SESSIONS_ROWS, data)
  return (
    <HostedPage data={data} section="sessions">
      <Group name="sessions" title="Sessions" untitled>
        {draw('defaultBackend')}
        {draw('quitSessions')}
        {draw('archive')}
      </Group>
      <Group
        name="notifications"
        title="Phone notifications"
        aside={
          <Button kind="quiet" className="-mr-2" data-settings-open="computers" icon={<PhoneIcon width={14} height={14} />} onClick={() => onShowSection?.('computers')}>
            Manage phones
          </Button>
        }
      >
        {draw('notifyDefault')}
        {draw('notifyFromComputer')}
      </Group>
      <Group name="device" title="On this device">
        {draw('newSessionView')}
        {draw('restoreWithoutAsking')}
      </Group>
    </HostedPage>
  )
}

/**
 * What Default program offers: the programs installed on the computer, in its
 * order, and the one chosen where it is not found, said so, since new sessions
 * then start on the first installed. Before they are read, the one chosen alone.
 */
export function defaultBackendChoices(agents: readonly AgentSetup[] | null, chosen: string): { id: string; label: string }[] {
  const installed = (agents ?? []).filter((agent) => agent.installed).map((agent) => ({ id: agent.id, label: agent.name }))
  if (installed.some((choice) => choice.id === chosen)) return installed
  const name = agents?.find((agent) => agent.id === chosen)?.name ?? backendName(chosen)
  return [...installed, { id: chosen, label: agents === null ? name : `${name} (not found)` }]
}
