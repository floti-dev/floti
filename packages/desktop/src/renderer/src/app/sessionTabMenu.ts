import {
  NOTIFY_LEVEL_LABELS,
  NOTIFY_LEVELS,
  type NotifyLevel,
  type ServerShare,
  type SessionRecord
} from '@floti/core/types'
import type { MenuEntry } from '@floti/ui'

/** The session tab menu's Close tab, keep running. */
export const KEEP_RUNNING = 'keep-running'

const NOTIFY = 'notify:'

/** What a server's rows in the menu do with it. */
export type ShareAct = 'open' | 'copy' | 'stop' | 'share'

/** Why a server that is not shared is not, beside its Share row. */
const NOT_SHARED: Partial<Record<ServerShare['phase'], string>> = {
  starting: 'Sharing…',
  refused: 'Refuses its link',
  failed: 'Failed'
}

/** The menu's rows for one server: its link's, or the one that shares it. */
function serverRows({ session, port, phase, address }: ServerShare): MenuEntry[] {
  const id = (act: ShareAct): string => `server:${act}:${String(session)}:${String(port)}`
  const name = `port ${String(port)}`
  if (address !== null) {
    return [
      { kind: 'separator', id: `${id('open')}:separator` },
      { kind: 'heading', id: `${id('open')}:heading`, label: `Port ${String(port)}` },
      { kind: 'item', id: id('open'), label: 'Open link' },
      { kind: 'item', id: id('copy'), label: 'Copy link' },
      { kind: 'item', id: id('stop'), label: 'Stop sharing' }
    ]
  }
  const hint = NOT_SHARED[phase]
  return [
    {
      kind: 'item',
      id: id('share'),
      label: `Share ${name}`,
      disabled: phase === 'starting',
      ...(hint === undefined ? {} : { hint, hintSans: true })
    }
  ]
}

/** What the menu's row `item` does with which server, or null for another row. */
export function serverChoice(item: string): { act: ShareAct; session: number; port: number } | null {
  const [, act, session, port] = /^server:(open|copy|stop|share):(\d+):(\d+)$/.exec(item) ?? []
  return act === undefined ? null : { act: act as ShareAct, session: Number(session), port: Number(port) }
}

/**
 * What a session tab's menu offers: Close tab, keep running, the links of the
 * servers it runs, and what the user's phones are told of the session, where
 * its host says that. A session that has ended has no menu.
 */
export function sessionTabMenu(record: SessionRecord | undefined, servers: readonly ServerShare[] = []): MenuEntry[] {
  if (record?.status !== 'running') return []
  const shared = servers.filter(({ address }) => address !== null)
  const others = servers.filter(({ address }) => address === null)
  const entries: MenuEntry[] = [
    { kind: 'item', id: KEEP_RUNNING, label: 'Close tab, keep running' },
    ...shared.flatMap(serverRows),
    ...(others.length === 0 ? [] : [{ kind: 'separator', id: 'server-separator' } as const]),
    ...others.flatMap(serverRows)
  ]
  const { notify } = record
  if (notify === undefined) return entries
  return [
    ...entries,
    { kind: 'separator', id: 'notify-separator' },
    { kind: 'heading', id: 'notify-heading', label: 'Notifications' },
    ...NOTIFY_LEVELS.map(
      (level): MenuEntry => ({
        kind: 'item',
        id: `${NOTIFY}${level}`,
        label: NOTIFY_LEVEL_LABELS[level],
        checked: notify.level === level,
        ...(notify.defaultLevel === level ? { hint: 'Default', hintSans: true } : {})
      })
    )
  ]
}

/**
 * The level the menu's row `item` chooses for `record`, or undefined for
 * another row. The default's row has the session follow the default (null),
 * so it follows a later change to it too.
 */
export function notifyChoice(record: SessionRecord | undefined, item: string): NotifyLevel | null | undefined {
  const level = NOTIFY_LEVELS.find((each) => item === `${NOTIFY}${each}`)
  if (level === undefined || record?.notify === undefined) return undefined
  return level === record.notify.defaultLevel ? null : level
}
