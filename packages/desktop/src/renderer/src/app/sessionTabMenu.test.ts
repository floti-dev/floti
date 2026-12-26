import type { ServerShare, SessionNotifyLevel, SessionRecord } from '@floti/core'
import { describe, expect, it } from 'vitest'
import { KEEP_RUNNING, notifyChoice, serverChoice, sessionTabMenu } from './sessionTabMenu'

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

  it('offers each shared server’s link to open, copy and stop, and to share any other', () => {
    const server = (port: number, phase: ServerShare['phase'], address: string | null = null): ServerShare => ({
      session: 9,
      port,
      phase,
      address
    })
    const menu = sessionTabMenu(running(), [
      server(8080, 'private'),
      server(5173, 'shared', 'https://computer.example.ts.net:5173'),
      server(8081, 'refused'),
      server(8082, 'starting')
    ])
    expect(
      menu.flatMap((entry) =>
        entry.kind === 'separator'
          ? []
          : [entry.kind === 'heading' ? entry.label : [entry.id, entry.label, entry.hint, entry.disabled ?? false]]
      )
    ).toEqual([
      [KEEP_RUNNING, 'Close tab, keep running', undefined, false],
      'Port 5173',
      ['server:open:9:5173', 'Open link', undefined, false],
      ['server:copy:9:5173', 'Copy link', undefined, false],
      ['server:stop:9:5173', 'Stop sharing', undefined, false],
      ['server:share:9:8080', 'Share port 8080', undefined, false],
      ['server:share:9:8081', 'Share port 8081', 'Refuses its link', false],
      ['server:share:9:8082', 'Share port 8082', 'Sharing…', true]
    ])
    expect(serverChoice('server:stop:9:5173')).toEqual({ act: 'stop', session: 9, port: 5173 })
    expect(serverChoice(KEEP_RUNNING)).toBeNull()
  })

  it('chooses a level of the session’s own, or the default to follow it again', () => {
    const child = running({ level: 'needsMe', isDefault: true, defaultLevel: 'needsMe' })
    expect(notifyChoice(child, 'notify:every')).toBe('every')
    expect(notifyChoice(child, 'notify:needsMe')).toBeNull()
    expect(notifyChoice(child, KEEP_RUNNING)).toBeUndefined()
    expect(notifyChoice(running(), 'notify:every')).toBeUndefined()
  })
})
