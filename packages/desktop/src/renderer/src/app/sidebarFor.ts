import type { PaneRef } from '@floti/core/types'

/** What the sidebar can show: the lists the rail opens and tabs are opened from. */
export type SidebarView = 'sessions' | 'files' | 'profiles' | 'agents' | 'settings' | `plugin:${string}`

/**
 * The sidebar a tab carries on from, or null for a tab that needs none.
 *
 * The rail starts a piece of work and the tab it leaves open carries on with
 * it: clicking the tab, while the sidebar is open, points it at this view, so
 * nobody has to return to the rail for a list the tab already belongs to. A tab with no list of its own
 * (Browser, an artifact, a conversation from History) leaves the sidebar as it is. An agent's page brings back Agents. Profiles is reached from the rail alone - a session started
 * from a profile is a session, and belongs to Sessions.
 */
export function sidebarFor(ref: PaneRef): SidebarView | null {
  switch (ref.kind) {
    case 'session':
    case 'terminal':
    case 'project':
    case 'sessions':
    case 'restore':
      return 'sessions'
    case 'file':
      return 'files'
    case 'settings':
      return 'settings'
    case 'agent':
    case 'agent-draft':
      return 'agents'
    case 'conversation':
    case 'artifacts':
    case 'artifact':
    case 'browser':
    case 'plugin':
    case 'plugin-pages':
      return null
  }
}

/**
 * The view a tab click switches the sidebar to, or null to leave it as it is.
 *
 * Only the rail, the sidebar's own controls and a request for one of its views
 * open the sidebar; a tab click never does. A put-away sidebar stays put away,
 * and an open one follows the tab clicked.
 */
export function sidebarOnTabClick(ref: PaneRef, sidebarHidden: boolean): SidebarView | null {
  return sidebarHidden ? null : sidebarFor(ref)
}
