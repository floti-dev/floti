import type { PublicLink, ServerShare, SessionNotifyLevel, SessionRecord } from '@floti/core'
import { describe, expect, it } from 'vitest'
import { END_SESSION, notifyChoice, serverChoice, SESSION_DETAILS, sessionTabMenu } from './sessionTabMenu'

const running = (notify?: SessionNotifyLevel): SessionRecord =>
  ({ id: 7, status: 'running', ...(notify === undefined ? {} : { notify }) }) as SessionRecord

const rows = (record: SessionRecord): unknown[] =>
  sessionTabMenu(record).flatMap((entry) =>
    entry.kind === 'item' && entry.checked !== undefined ? [[entry.label, entry.checked, entry.hint]] : []
  )

describe('a session’s own menu', () => {
  it('offers the three levels, with the one the session has ticked and the default marked', () => {
    const record = running({ level: 'off', isDefault: false, defaultLevel: 'every' })
    expect(sessionTabMenu(record)).toContainEqual({ kind: 'heading', id: 'notify-heading', label: 'Notifications' })
    expect(rows(record)).toEqual([
      ['Every response', false, 'Default'],
      ['Only when it needs me', false, undefined],
      ['Off', true, undefined]
    ])
  })

  it('offers no levels where the host does not say one, and only its Details once the session has ended', () => {
    expect(sessionTabMenu(running()).map((entry) => entry.id)).toEqual(['end-separator', SESSION_DETAILS, END_SESSION])
    expect(sessionTabMenu({ ...running(), status: 'exited' }).map((entry) => entry.id)).toEqual([SESSION_DETAILS])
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
      'Port 5173',
      ['server:open:9:5173', 'Open link', undefined, false],
      ['server:copy:9:5173', 'Copy link', undefined, false],
      ['server:stop:9:5173', 'Stop sharing', undefined, false],
      ['server:share:9:8080', 'Share port 8080', undefined, false],
      ['server:share:9:8081', 'Share port 8081', 'Refuses its link', false],
      ['server:share:9:8082', 'Share port 8082', 'Sharing…', true],
      [SESSION_DETAILS, 'Details', undefined, false],
      [END_SESSION, 'End session', undefined, false]
    ])
    expect(serverChoice('server:stop:9:5173')).toEqual({ act: 'stop', isPublic: false, session: 9, port: 5173 })
    expect(serverChoice(END_SESSION)).toBeNull()
  })

  it('marks a public link as public, and offers one where the host makes them', () => {
    const none = { phase: 'failed', address: null, problem: 'Off.', allowAt: null, settling: false } as const
    const menu = sessionTabMenu(running(), [
      {
        session: 9,
        port: 5173,
        phase: 'shared',
        address: 'https://computer.example.ts.net:5173',
        public: { ...none, phase: 'shared', address: 'https://computer.example.ts.net' }
      },
      { session: 9, port: 8080, phase: 'private', address: null, public: null },
      { session: 9, port: 8081, phase: 'shared', address: 'https://a', public: { ...none, allowAt: 'https://b' } }
    ])
    const labels = menu.flatMap((entry) => (entry.kind === 'separator' ? [] : [entry.label]))
    expect(labels).toEqual([
      'Port 5173',
      ...['Open link', 'Copy link', 'Stop sharing'],
      'Port 5173, public',
      ...['Open link', 'Copy link', 'Stop sharing'],
      'Port 8081',
      ...['Open link', 'Copy link', 'Stop sharing'],
      'Off.',
      'Share port 8081 publicly',
      'Allow public links in Tailscale',
      'Share port 8080',
      'Share port 8080 publicly',
      'Details',
      'End session'
    ])
    expect(serverChoice('public:stop:9:5173')).toEqual({ act: 'stop', isPublic: true, session: 9, port: 5173 })
  })

  it('says in one line why there is no public link, and stops one that is being made', () => {
    const link = { phase: 'failed', address: null, problem: null, allowAt: null, settling: false } as const
    const labels = (open: PublicLink) =>
      sessionTabMenu(running(), [{ session: 9, port: 5173, phase: 'private', address: null, public: open }])
        .slice(0, -2)
        .flatMap((entry) => (entry.kind === 'separator' ? [] : [entry.label]))
    const full = 'All public ports are in use.'
    expect(labels({ ...link, problem: full })).toEqual([full, 'Share port 5173 publicly', 'Share port 5173'])
    const off = 'Public links are off in your tailnet.'
    expect(labels({ ...link, problem: off, allowAt: 'https://a' })).toEqual([
      off,
      'Share port 5173 publicly',
      'Allow public links in Tailscale',
      'Share port 5173'
    ])
    expect(labels({ ...link, phase: 'starting' })).toEqual(['Port 5173, public', 'Stop sharing', 'Share port 5173'])
  })

  it('chooses a level of the session’s own, or the default to follow it again', () => {
    const child = running({ level: 'needsMe', isDefault: true, defaultLevel: 'needsMe' })
    expect(notifyChoice(child, 'notify:every')).toBe('every')
    expect(notifyChoice(child, 'notify:needsMe')).toBeNull()
    expect(notifyChoice(child, END_SESSION)).toBeUndefined()
    expect(notifyChoice(running(), 'notify:every')).toBeUndefined()
  })
})
