import { NOTIFY_LEVEL_LABELS, NOTIFY_LEVELS, type NotifyLevel, type SessionRecord } from '@floti/core/types'
import type { MenuEntry } from '@floti/ui'

/** The session tab menu's Close tab, keep running. */
export const KEEP_RUNNING = 'keep-running'

const NOTIFY = 'notify:'

/**
 * What a session tab's menu offers: Close tab, keep running, and what the
 * user's phones are told of the session, where its host says that. A session
 * that has ended has no menu.
 */
export function sessionTabMenu(record: SessionRecord | undefined): MenuEntry[] {
  if (record?.status !== 'running') return []
  const entries: MenuEntry[] = [{ kind: 'item', id: KEEP_RUNNING, label: 'Close tab, keep running' }]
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
