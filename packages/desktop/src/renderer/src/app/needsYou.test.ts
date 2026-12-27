import { LOCAL_HOST_KEY, type ChildMember, type StandingNotice } from '@floti/core/types'
import { describe, expect, it } from 'vitest'
import { noticeKey, type NoticesView } from './host/notices'
import { needsYouAlerts, needsYouKeys, needsYouToasts, pruneClosed, type HostAttention, type InView } from './needsYou'

const session = (id: number, parentId?: number, status = 'running'): ChildMember => ({
  id,
  status,
  ...(parentId === undefined ? {} : { parentId, parentName: 'lead' })
})

/** The parent, 1, running four children, 2 to 5. */
const FAMILY = [session(1), session(2, 1), session(3, 1), session(4, 1), session(5, 1)]

const waiting = (childId: number, over: Partial<StandingNotice> = {}): StandingNotice => ({
  id: `needs-you-${childId}`,
  kind: 'needs-you',
  parentId: 1,
  parentName: 'lead',
  childId,
  childName: `worker-${childId}`,
  text: 'permission prompt',
  since: '2026-11-06T10:00:00Z',
  limit: null,
  allowMore: null,
  cause: null,
  ...over
})

const view = (notices: StandingNotice[], atConnect: StandingNotice[] = []): NoticesView => ({
  notices,
  away: notices.filter((notice) => atConnect.some((each) => noticeKey(each) === noticeKey(notice))),
  atConnect: new Set(atConnect.map(noticeKey))
})

const hostOf = (notices: StandingNotice[], atConnect: StandingNotice[] = [], sessions = FAMILY): HostAttention<ChildMember> => ({
  host: LOCAL_HOST_KEY,
  notices: view(notices, atConnect),
  sessions
})

/** What the window has on screen: these children, as a panel or a capsule. */
const showing =
  (...ids: number[]): InView<ChildMember> =>
  (_, child) =>
    ids.includes(child.id)

describe('the toasts for children that need a person', () => {
  it('gives a child that is on screen no toast', () => {
    expect(needsYouToasts([hostOf([waiting(2)])], showing(2), new Set())).toEqual([])
  })

  it('names a child that is on screen nowhere, what it waits on and who started it', () => {
    expect(needsYouToasts([hostOf([waiting(4, { text: 'question' })])], showing(2), new Set())).toEqual([
      {
        key: `${LOCAL_HOST_KEY}\nneeds-you-4\n2026-11-06T10:00:00Z`,
        host: LOCAL_HOST_KEY,
        childId: 4,
        childName: 'worker-4',
        waitsOn: 'question',
        startedBy: 'lead'
      }
    ])
  })

  it('leaves what stood when the connection opened to While you were away, which lists it', () => {
    const before = waiting(3)
    const after = waiting(2, { since: '2026-11-06T10:30:00Z' })
    const toasts = needsYouToasts([hostOf([before, after], [before])], showing(), new Set())
    expect(toasts.map((toast) => toast.childId)).toEqual([2])
  })

  it('is one for each needs-you notice, and none for a limit or an error notice, an ended child or a child not listed', () => {
    const family = [...FAMILY.slice(0, 3), session(4, 1, 'exited'), session(5, 1)]
    const notices = [
      waiting(2),
      waiting(3, { id: 'notice-7', kind: 'limit', text: 'lead has made 16 starts' }),
      waiting(4),
      waiting(7),
      waiting(5)
    ]
    const toasts = needsYouToasts([hostOf(notices, [], family)], showing(), new Set())
    expect(toasts.map((toast) => toast.childId)).toEqual([2, 5])
  })

  it('is none for a command child, which has no conversation to wait in, whatever a notice says', () => {
    const family = [...FAMILY.slice(0, 2), { ...session(3, 1), command: 'pnpm test' }]
    const sessions = [waiting(2), waiting(3)]
    expect(needsYouToasts([hostOf(sessions, [], family)], showing(), new Set()).map((toast) => toast.childId)).toEqual([2])
  })

  it('is closed for this window by its close button, and a child that waits again is a new toast', () => {
    const first = waiting(2)
    const [toast] = needsYouToasts([hostOf([first])], showing(), new Set())
    const closed = new Set([toast!.key])
    expect(needsYouToasts([hostOf([first])], showing(), closed)).toEqual([])
    const again = waiting(2, { since: '2026-11-06T11:00:00Z' })
    expect(needsYouToasts([hostOf([again])], showing(), closed)).toHaveLength(1)
  })

  it('is gone when the child stops waiting, and what was closed is forgotten with it', () => {
    const notice = waiting(2)
    const [toast] = needsYouToasts([hostOf([notice])], showing(), new Set())
    expect(needsYouToasts([hostOf([])], showing(), new Set())).toEqual([])
    const closed = new Set([toast!.key, 'devbox\nneeds-you-9\nold'])
    expect(pruneClosed(closed, [hostOf([notice])])).toEqual(new Set([toast!.key]))
    expect(pruneClosed(closed, [hostOf([])])).toEqual(new Set())
    const same = new Set([toast!.key])
    expect(pruneClosed(same, [hostOf([notice])])).toBe(same)
  })

  it('keeps the same notice number on two hosts apart', () => {
    const there: HostAttention<ChildMember> = { ...hostOf([waiting(2)]), host: 'devbox' }
    const toasts = needsYouToasts([hostOf([waiting(2)]), there], showing(), new Set())
    expect(toasts.map((toast) => toast.host)).toEqual([LOCAL_HOST_KEY, 'devbox'])
    expect(new Set(toasts.map((toast) => toast.key)).size).toBe(2)
  })
})

const nobody = (): boolean => false

describe('the OS notification for a child that begins to need a person', () => {
  it('S12: names the child, what it waits on and who started it, for the child to show on its host', () => {
    expect(needsYouAlerts([hostOf([waiting(3)])], new Set(), nobody)).toEqual([
      {
        key: `${LOCAL_HOST_KEY}\nneeds-you-3\n2026-11-06T10:00:00Z`,
        host: LOCAL_HOST_KEY,
        id: 3,
        title: 'worker-3 needs you',
        body: 'permission prompt, started by lead'
      }
    ])
  })

  it('S12: shows nothing of a child that somebody sees', () => {
    expect(needsYouAlerts([hostOf([waiting(2), waiting(3)])], new Set(), (_, child) => child.id === 3).map(({ id }) => id)).toEqual([2])
  })

  it('does not tell again of what it already told, and tells of the same child waiting again', () => {
    const first = waiting(3)
    const [alert] = needsYouAlerts([hostOf([first])], new Set(), nobody)
    expect(needsYouAlerts([hostOf([first])], new Set([alert!.key]), nobody)).toEqual([])
    const again = waiting(3, { since: '2026-11-06T12:00:00Z' })
    expect(needsYouAlerts([hostOf([again])], new Set([alert!.key]), nobody)).toHaveLength(1)
  })

  it('leaves what stood when the connection opened to While you were away', () => {
    const before = waiting(3)
    const after = waiting(2, { since: '2026-11-06T10:30:00Z' })
    const alerts = needsYouAlerts([hostOf([before, after], [before])], new Set(), nobody)
    expect(alerts.map((alert) => alert.id)).toEqual([2])
  })

  it('tells nothing of a limit notice or an error notice', () => {
    const limit = waiting(3, { id: 'notice-1', kind: 'limit' })
    expect(needsYouAlerts([hostOf([limit])], new Set(), nobody)).toEqual([])
    expect(needsYouKeys([hostOf([limit, waiting(2)])])).toEqual([`${LOCAL_HOST_KEY}\nneeds-you-2\n2026-11-06T10:00:00Z`])
  })
})
