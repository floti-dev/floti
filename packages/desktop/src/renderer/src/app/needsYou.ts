import {
  isCommandChild,
  type ChildMember,
  type StandingNotice
} from '@floti/core/types'
import { useCallback, useEffect, useRef, useState } from 'react'
import type { NoticesView } from './host/notices'
import { noticeKey } from './host/notices'

/**
 * A child that needs a person, as this window tells them of it: a toast for
 * one that is not on screen, and an OS notification while
 * the window is not in front. The host keeps the notices (`notices:changed`)
 * and ends a needs-you notice when its child stops waiting, so a toast is
 * derived from them and is gone by itself when the child answers.
 */

/** One host's notices and its listed sessions, as the window has them. */
export interface HostAttention<T extends ChildMember> {
  host: string
  notices: NoticesView
  sessions: readonly T[]
}

/** One toast: a child that needs a person, who started it and what it waits on. */
export interface NeedsYouToastView {
  /** Names this toast in this window; a child that waits again is a new one. */
  key: string
  host: string
  childId: number
  childName: string
  /** What it waits on: the permission prompt, question or sign-in, or the agent's own sentence. */
  waitsOn: string
  /** The session that started it. */
  startedBy: string
}

/** Whether a child is on screen: as a panel, or as a capsule of the session that started it. */
export type InView<T extends ChildMember> = (host: string, child: T) => boolean

const toastKey = (host: string, notice: StandingNotice): string => `${host}\n${noticeKey(notice)}`

/** The needs-you notices of one host that belong to a running child this window lists. */
function needsYouOf<T extends ChildMember>(attention: HostAttention<T>): Array<{ notice: StandingNotice; child: T }> {
  const out: Array<{ notice: StandingNotice; child: T }> = []
  for (const notice of attention.notices.notices) {
    if (notice.kind !== 'needs-you' || notice.childId === null) continue
    const child = attention.sessions.find((session) => session.id === notice.childId)
    // A command that reports it needs the user is drawn and counted so, and raises no toast.
    if (child === undefined || child.status !== 'running' || isCommandChild(child)) continue
    out.push({ notice, child })
  }
  return out
}

/**
 * The toasts to show: one for each needs-you notice whose child is on screen
 * nowhere, none for one whose panel or capsule is (`isInView`), which says it
 * there, and none for one that stood when
 * the window connected: While you were away lists it. `closed` holds the toasts the
 * user closed in this window.
 */
export function needsYouToasts<T extends ChildMember>(
  hosts: readonly HostAttention<T>[],
  isInView: InView<T>,
  closed: ReadonlySet<string>
): NeedsYouToastView[] {
  const toasts: NeedsYouToastView[] = []
  for (const attention of hosts) {
    for (const { notice, child } of needsYouOf(attention)) {
      const key = toastKey(attention.host, notice)
      if (closed.has(key) || attention.notices.atConnect.has(noticeKey(notice))) continue
      if (isInView(attention.host, child)) continue
      toasts.push({
        key,
        host: attention.host,
        childId: child.id,
        childName: notice.childName ?? '',
        waitsOn: notice.text,
        startedBy: notice.parentName
      })
    }
  }
  return toasts
}

/** `closed` with the toasts that no longer stand forgotten, so it does not grow, or the same set when none left. */
export function pruneClosed(
  closed: ReadonlySet<string>,
  hosts: ReadonlyArray<Pick<HostAttention<ChildMember>, 'host' | 'notices'>>
): ReadonlySet<string> {
  if (closed.size === 0) return closed
  const standing = new Set<string>()
  for (const { host, notices } of hosts) {
    for (const notice of notices.notices) standing.add(toastKey(host, notice))
  }
  const kept = [...closed].filter((key) => standing.has(key))
  return kept.length === closed.size ? closed : new Set(kept)
}

/** What the OS notification for a child that needs a person says, and the child it brings forward when clicked. */
export interface NeedsYouAlert {
  key: string
  host: string
  id: number
  title: string
  body: string
}

/**
 * The notifications to show now: each needs-you notice that began since the
 * window's connection to its host opened (those standing then are listed under
 * While you were away) and has not been shown yet. `seen` is the keys already
 * shown; the caller keeps it. Nothing is shown of one that is seen (`inFront`).
 */
export function needsYouAlerts<T extends ChildMember>(
  hosts: readonly HostAttention<T>[],
  seen: ReadonlySet<string>,
  inFront: InView<T>
): NeedsYouAlert[] {
  const alerts: NeedsYouAlert[] = []
  for (const attention of hosts) {
    for (const { notice, child } of needsYouOf(attention)) {
      const key = toastKey(attention.host, notice)
      if (seen.has(key) || attention.notices.atConnect.has(noticeKey(notice)) || inFront(attention.host, child)) continue
      alerts.push({
        key,
        host: attention.host,
        id: child.id,
        title: `${notice.childName ?? 'A session'} needs you`,
        body: `${notice.text}, started by ${notice.parentName}`
      })
    }
  }
  return alerts
}

/** Every needs-you notice of `hosts` as its key, which is `seen` once told of or while the window is in front. */
export function needsYouKeys(hosts: ReadonlyArray<Pick<HostAttention<ChildMember>, 'host' | 'notices'>>): string[] {
  const keys: string[] = []
  for (const { host, notices } of hosts) {
    for (const notice of notices.notices) if (notice.kind === 'needs-you') keys.push(toastKey(host, notice))
  }
  return keys
}

export interface UseNeedsYouDeps<T extends ChildMember> {
  hosts: readonly HostAttention<T>[]
  isInView: InView<T>
  /** Whether somebody is in a window where they see what a child needs. */
  inFront: InView<T>
  /** Hands main the notification to show (`windowSessions:needsYou`). */
  notify: (alert: NeedsYouAlert) => void
}

export interface NeedsYou {
  toasts: NeedsYouToastView[]
  /** The toast's close button: closes it in this window. */
  closeToast: (key: string) => void
}

/**
 * The window's needs-you state: its toasts, and the OS notification for each
 * child that begins to need a person where nobody looks. A notice is told of
 * once; one that began where somebody looked is not told of when they leave.
 */
export function useNeedsYou<T extends ChildMember>(deps: UseNeedsYouDeps<T>): NeedsYou {
  const { hosts, isInView } = deps
  const [closed, setClosed] = useState<ReadonlySet<string>>(new Set())
  const seen = useRef<Set<string>>(new Set())
  const latest = useRef(deps)
  useEffect(() => {
    latest.current = deps
  })

  const toasts = needsYouToasts(hosts, isInView, closed)

  useEffect(() => {
    const { inFront, notify } = latest.current
    const keys = needsYouKeys(hosts)
    const standing = new Set(keys)
    // A notice that ended is forgotten, so the same child waiting again is told of again.
    for (const key of [...seen.current]) if (!standing.has(key)) seen.current.delete(key)
    for (const alert of needsYouAlerts(hosts, seen.current, inFront)) {
      seen.current.add(alert.key)
      notify(alert)
    }
    // What began where somebody looked was seen there, and is not told of when they leave.
    for (const attention of hosts) {
      for (const { notice, child } of needsYouOf(attention)) if (inFront(attention.host, child)) seen.current.add(toastKey(attention.host, notice))
    }
  }, [hosts])

  // What was closed is forgotten with the notice, each time another is closed.
  const closeToast = useCallback(
    (key: string) =>
      setClosed((current) => pruneClosed(new Set(current).add(key), latest.current.hosts)),
    []
  )
  return { toasts, closeToast }
}
