import {
  NOTIFY_LEVEL_LABELS,
  NOTIFY_LEVELS,
  type NotifyLevel,
  type ServerShare,
  type SessionRecord
} from '@floti/core/types'
import type { MenuEntry } from '@floti/ui'

/** End session: closing its panel leaves it running. */
export const END_SESSION = 'end-session'
/** It leaves the group it stands in. */
export const TAKE_OUT = 'take-out'
/** What it was launched as, and what it runs. */
export const SESSION_DETAILS = 'details'

const DETAILS: MenuEntry = { kind: 'item', id: SESSION_DETAILS, label: 'Details' }

const NOTIFY = 'notify:'

/** What a server's rows in the menu do with one of its links. `allow` opens the page where public links are allowed. */
export type ShareAct = 'open' | 'copy' | 'stop' | 'share' | 'allow'

/** Why a server that is not shared is not, beside its Share row. */
const NOT_SHARED: Partial<Record<ServerShare['phase'], string>> = {
  starting: 'Sharing…',
  refused: 'Refuses its link',
  failed: 'Failed'
}

const idOf = (act: ShareAct, { session, port }: ServerShare, isPublic: boolean): string =>
  `${isPublic ? 'public' : 'server'}:${act}:${String(session)}:${String(port)}`

/** The rows of a link that is up. */
function linkRows(server: ServerShare, isPublic: boolean): MenuEntry[] {
  const id = (act: ShareAct): string => idOf(act, server, isPublic)
  return [
    { kind: 'separator', id: `${id('open')}:separator` },
    { kind: 'heading', id: `${id('open')}:heading`, label: `Port ${String(server.port)}${isPublic ? ', public' : ''}` },
    { kind: 'item', id: id('open'), label: 'Open link' },
    { kind: 'item', id: id('copy'), label: 'Copy link' },
    { kind: 'item', id: id('stop'), label: 'Stop sharing' }
  ]
}

/** The row that shares a server where it has no link yet. */
function shareRow(server: ServerShare, isPublic: boolean, phase?: ServerShare['phase']): MenuEntry {
  const hint = phase === undefined ? undefined : NOT_SHARED[phase]
  return {
    kind: 'item',
    id: idOf('share', server, isPublic),
    label: `Share port ${String(server.port)}${isPublic ? ' publicly' : ''}`,
    disabled: phase === 'starting',
    ...(hint === undefined ? {} : { hint, hintSans: true })
  }
}

/** The group of a public link that is there, is being made, or came to nothing for a reason that is said. */
function publicRows(server: ServerShare): MenuEntry[] {
  const { port, public: link } = server
  if (link == null) return []
  if (link.address !== null) return linkRows(server, true)
  const group = (label: string, rows: MenuEntry[]): MenuEntry[] => [
    { kind: 'separator', id: `${idOf('share', server, true)}:separator` },
    { kind: 'heading', id: `${idOf('share', server, true)}:heading`, label },
    ...rows
  ]
  if (link.phase === 'starting') {
    const stop = { kind: 'item', id: idOf('stop', server, true), label: 'Stop sharing' } as const
    return group(`Port ${String(port)}, public`, [{ ...stop, hint: 'Sharing…', hintSans: true }])
  }
  if (link.problem === null) return []
  return group(link.problem, [
    shareRow(server, true),
    ...(link.allowAt === null
      ? []
      : [{ kind: 'item', id: idOf('allow', server, true), label: 'Allow public links in Tailscale' } as const])
  ])
}

/** What the menu's row `item` does with which server's link, or null for another row. */
export function serverChoice(item: string): { act: ShareAct; isPublic: boolean; session: number; port: number } | null {
  const [, link, act, session, port] = /^(server|public):(open|copy|stop|share|allow):(\d+):(\d+)$/.exec(item) ?? []
  return act === undefined
    ? null
    : { act: act as ShareAct, isPublic: link === 'public', session: Number(session), port: Number(port) }
}

/**
 * What a session's own menu offers: the links of the servers it runs, what the
 * user's phones are told of it, where its host says that, its Details and its
 * end. One that has ended has only its Details.
 */
export function sessionMenu(record: SessionRecord | undefined, servers: readonly ServerShare[] = []): MenuEntry[] {
  if (record === undefined) return []
  if (record.status !== 'running') return [DETAILS]
  const links = servers.flatMap((server) => [
    ...(server.address === null ? [] : linkRows(server, false)),
    ...publicRows(server)
  ])
  const others = servers.flatMap((server) => [
    ...(server.address === null ? [shareRow(server, false, server.phase)] : []),
    ...(server.public === undefined || publicRows(server).length > 0
      ? []
      : [shareRow(server, true, server.public?.phase)])
  ])
  const { notify } = record
  const levels: MenuEntry[] =
    notify === undefined
      ? []
      : [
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
  return [
    ...links,
    ...(others.length === 0 ? [] : [{ kind: 'separator', id: 'server-separator' } as const]),
    ...others,
    ...levels,
    { kind: 'separator', id: 'end-separator' },
    DETAILS,
    { kind: 'item', id: END_SESSION, label: 'End session' }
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
