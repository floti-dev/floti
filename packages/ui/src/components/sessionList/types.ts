import type { SessionState } from '../../lib/sessionstate'
import type { CapsuleRequest, PanelSubject } from '../panels'

/** What a session asks, or a child of it, under its row. */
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

/** One session or plain terminal of the sidebar. */
export interface SidebarSession {
  /** The host it runs on, by its key. */
  host: string
  /** Its panel's id, or its own where it has no panel here. */
  id: string
  name: string
  /** What tells it from another of the same name, in its accessible name: "terminal 2". */
  apart?: string | undefined
  /** The project it runs in, by its name. */
  project: string
  /** The computer it runs on, or null while there is only one. */
  computer: string | null
  kind: 'agent' | 'command' | 'terminal'
  /** Its agent CLI, or null for what runs on none. */
  backend: string | null
  state: SessionState | null
  /** The short word at its right: "needs you", "4m", "idle". */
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
  /** How many panels are in it, said in place of its sessions. */
  panels?: number
  needsYou: boolean
  shown: boolean
  away: boolean
}
