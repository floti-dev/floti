import type { SessionNotifyLevel, SessionRecord } from '@floti/core'
import { describe, expect, it } from 'vitest'
import { KEEP_RUNNING, notifyChoice, sessionTabMenu } from './sessionTabMenu'

const running = (notify?: SessionNotifyLevel): SessionRecord =>
  ({ id: 7, status: 'running', ...(notify === undefined ? {} : { notify }) }) as SessionRecord

const rows = (record: SessionRecord): unknown[] =>
  sessionTabMenu(record).flatMap((entry) =>
    entry.kind === 'item' && entry.checked !== undefined ? [[entry.label, entry.checked, entry.hint]] : []
  )

describe('a session tab’s menu', () => {
  it('offers the three levels, with the one the session has ticked and the default marked', () => {
    const record = running({ level: 'off', isDefault: false, defaultLevel: 'every' })
    expect(sessionTabMenu(record)).toContainEqual({ kind: 'heading', id: 'notify-heading', label: 'Notifications' })
    expect(rows(record)).toEqual([
      ['Every response', false, 'Default'],
      ['Only when it needs me', false, undefined],
      ['Off', true, undefined]
    ])
  })

  it('offers no levels where the host does not say one, and nothing once the session has ended', () => {
    expect(sessionTabMenu(running()).map((entry) => entry.id)).toEqual([KEEP_RUNNING])
    expect(sessionTabMenu({ ...running(), status: 'exited' })).toEqual([])
    expect(sessionTabMenu(undefined)).toEqual([])
  })

  it('chooses a level of the session’s own, or the default to follow it again', () => {
    const child = running({ level: 'needsMe', isDefault: true, defaultLevel: 'needsMe' })
    expect(notifyChoice(child, 'notify:every')).toBe('every')
    expect(notifyChoice(child, 'notify:needsMe')).toBeNull()
    expect(notifyChoice(child, KEEP_RUNNING)).toBeUndefined()
    expect(notifyChoice(running(), 'notify:every')).toBeUndefined()
  })
})
