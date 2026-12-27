import type { PaneEdge, ProjectKind, UrgentState } from '@floti/core/types'

/**
 * What the parts of a panel are drawn from: its header, the capsules of a
 * session, the menu of what opens beside, and where a drag lands. Said in
 * words and states, so the parts know nothing of arrangements or hosts.
 */

/** A session's state: `lost` while its host cannot be reached, null where the window cannot tell. */
export type PanelState = UrgentState | 'lost' | null

/** What a panel shows, which its icon says. A page's and a plugin's icon may be a picture. */
export type PanelIcon =
  | { kind: 'session'; backend: string | null }
  | { kind: 'command' | 'terminal' | 'file' | 'artifact' | 'settings' }
  | { kind: 'project'; project: ProjectKind }
  | { kind: 'page' | 'plugin'; picture: string | null }

/** A panel or a session by its name, as its header and what follows the pointer in a drag say it. */
export interface PanelSubject {
  name: string
  /** What tells it from another of the same name, in its accessible name: "terminal 2", "project". */
  apart?: string | undefined
  icon: PanelIcon
  /** Undefined for what has no state: a file, a page, an artifact. */
  state?: PanelState | undefined
  /** The session it belongs to: a child's parent, or whose terminal, file or page it is. Null when it is nobody's. */
  owner: string | null
  /** What is said after the owner: its program and project, or what it is ("Child session", "Artifact"). */
  facts: readonly string[]
  /** An artifact anybody who has its link can open. */
  isPublic?: boolean | undefined
}

/** Where a panel lands: beside one of a panel's edges, or all of an empty arrangement. */
export type Landing = PaneEdge | 'whole'

/** What can be opened beside a panel. */
export type BesideKind = 'file' | 'page' | 'artifact' | 'terminal' | 'session'

export interface BesideEntry {
  kind: BesideKind
  /** Why it cannot be opened now, or undefined when it can. */
  unavailable?: string | undefined
}

export type CapsuleAnswer = 'allowOnce' | 'deny'

/** What a session asks and may be answered here. */
export interface CapsuleRequest {
  /** What it asks to do. */
  text: string
  /** The text is a command line, not words. */
  isCommand: boolean
  /** The answers it takes. With none, it is answered in its own panel. */
  answers: readonly CapsuleAnswer[]
  /** An answer is on its way, or was given. */
  answered: boolean
  /** Why the last answer was not taken, or null. */
  problem: string | null
}

/** A web page the session its capsules stand in still drives, with no panel of its own. */
export interface PageCapsule {
  page: number
  name: string
  /** The site it is on. */
  site: string
  picture: string | null
}

/** A panel set aside while there is no room for it. */
export interface PanelCapsule {
  /** Its panel's id. */
  panel: string
  name: string
  icon: PanelIcon
  /** What it is, or where it is from. */
  what: string
  /** An artifact anybody who has its link can open. */
  isPublic?: boolean | undefined
}

/** A child session or command of the session its capsules stand in. */
export interface Capsule {
  id: number
  name: string
  /** Its agent CLI, or null for a command. */
  backend: string | null
  state: PanelState
  /** The most pressing state of what it started itself, or null (`foldedState`). */
  below: UrgentState | null
  /** What it says it is doing, or null when it says nothing. */
  doing: string | null
  /** How long it has been in its state, as short as a row has room for. */
  age: string | null
  request: CapsuleRequest | null
  /** It has a panel in the arrangement on show. */
  open: boolean
}
