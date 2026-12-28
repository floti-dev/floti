import type { SessionState } from '../../lib/sessionstate'
import type { PaneRect } from '@floti/core/types'
import type { CapsuleRequest, EndedSession, PanelIcon, PanelSubject } from '../panels'

/** What a session asks, or a child or terminal of it, under its row. */
export interface SidebarAsk {
  /** The session that asks, by the id its row or panel has. */
  id: string
  /** The child's name, or null when it is the row's own session. */
  child: string | null
  /** What it asks and takes for an answer, or null when only its own panel can say. */
  request: CapsuleRequest | null
}

/** A parent's refused start, under its row. */
export interface SidebarNotice {
  key: string
  text: string
  /** The host's full sentence. */
  detail?: string | undefined
  allowMore: number | null
}

/** A panel that is open beside a session, in the session's own arrangement. */
export interface BesidePanel {
  /** Its panel's id. */
  id: string
  name: string
  icon: PanelIcon
}

/** One row of the sidebar: a session, or a terminal or other panel of no session. */
export interface SidebarSession {
  /** The host it runs on, by its key. */
  host: string
  /** Its panel's id, or its own where it has no panel here. */
  id: string
  name: string
  /** What it is, in its accessible name, where that is no session: "terminal". */
  apart?: string | undefined
  /** The project it runs in, by its name, or empty where the row's name says it. */
  project: string
  /** The computer it runs on, or null while there is only one. */
  computer: string | null
  /** The other device a terminal was opened from. */
  openedBy?: string | undefined
  kind: 'agent' | 'command' | 'terminal' | 'panel'
  /** What a row of kind `panel` shows. */
  icon?: PanelIcon | undefined
  /** Its agent CLI, or null for what runs on none. */
  backend: string | null
  state: SessionState | null
  /** The short word at its right: "4m", "idle". One that needs the user says that in its place. */
  note: string
  /** What a pointer over it says: its folder, and what it waits for. */
  hint: string
  /** The role a person started it as. */
  role?: string | undefined
  /** The session that started it, where that one has ended. */
  parent?: string | undefined
  /** Started outside Floti: it has no panel here. */
  outside: boolean
  /** It has ended, and its row stays until it is closed. */
  ended: boolean
  /** Its computer cannot be reached: this is what it was last heard to be. */
  away: boolean
  shown: 'focused' | 'visible' | null
  /** It, or a child of it, made an artifact anybody who has its link can open. */
  isPublic?: boolean | undefined
  asks: readonly SidebarAsk[]
  /** What is open beside it, wherever that stands: docked, in a window of its own or set aside. */
  beside?: readonly BesidePanel[] | undefined
  notice?: SidebarNotice | undefined
  /** What follows the pointer when it is dragged beside a panel, or null when it cannot be. */
  drag: PanelSubject | null
}

/** One group of the sidebar. */
export interface SidebarGroup {
  host: string
  id: string
  name: string
  computer: string | null
  /** How many sessions are in it. */
  sessions: number
  /** How many panels are in it, said where it has no session. */
  panels: number
  /** Its sessions as the sidebar draws them under it. */
  rows: readonly SidebarSession[]
  /** Its sessions that ended, to resume. */
  ended: readonly EndedSession[]
  /** Where its panels stand, which its icon draws. */
  layout: readonly PaneRect[]
  /** It is no group of the person's, and can only be opened and removed (`OPEN_BEFORE`). */
  loose?: boolean | undefined
  needsYou: boolean
  shown: boolean
  away: boolean
}
