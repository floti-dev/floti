import {
  LOCAL_HOST_KEY,
  sessionLabel,
  type ArtifactRef,
  type ArtifactVersion,
  type HistorySession,
  type KeptArtifact,
  type SessionRecord
} from '@floti/core/types'
import type { DesktopBridge } from '../../../shared/ipc'
import { readable } from './errors'

/** The panel of an artifact on `host`. */
export function artifactRef(host: string, artifact: string): ArtifactRef {
  return host === LOCAL_HOST_KEY ? { kind: 'artifact', artifact } : { kind: 'artifact', artifact, host }
}

/** What an agent is asked: which artifact and version, then the user's own words. */
export function askMessage(artifact: Pick<KeptArtifact, 'id' | 'title'>, version: number, text: string): string {
  return `Change the artifact “${artifact.title}” (${artifact.id}, version ${String(version)}) and publish it as its next version:\n\n${text.trim()}`
}

/**
 * Who changes an artifact: the session that made the version while it runs,
 * the same conversation resumed once it has ended, and a new session where no
 * session of Floti's is known to have made it.
 */
export type AskRoute = { kind: 'live'; session: number; label: string } | { kind: 'ended'; session: number; label: string } | { kind: 'new'; label: string }

export const NEW_SESSION_ROUTE: AskRoute = { kind: 'new', label: 'Starts a session' }

export function askRoute(
  version: Pick<ArtifactVersion, 'session' | 'sessionTitle'> | undefined,
  sessions: readonly SessionRecord[]
): AskRoute {
  const session = version?.session ?? null
  if (session === null) return NEW_SESSION_ROUTE
  const record = sessions.find((each) => each.id === session)
  const name = record === undefined ? (version?.sessionTitle ?? 'its session') : sessionLabel(record)
  return record?.status === 'running'
    ? { kind: 'live', session, label: `To ${name}` }
    : { kind: 'ended', session, label: `Resumes ${name}` }
}

/** How far back a session's conversation is looked for. */
const HISTORY_LOOK = 1000

/** The conversation Floti's session `session` of a host was, from its history, or null when none there says so. */
export async function conversationOf(bridge: DesktopBridge, session: number): Promise<HistorySession | null> {
  const page = await bridge.invoke('history:sessions', { resumableOnly: true, limit: HISTORY_LOOK })
  return page.sessions.find((each) => each.hostSessionId === session) ?? null
}

/** Gives a session its next turn. Resolves to why it was not taken, or null. */
export async function giveTurn(bridge: DesktopBridge, session: number, text: string): Promise<string | null> {
  try {
    await bridge.invoke('session:enqueue', { hostSessionId: session, text })
    return null
  } catch (error) {
    return readable(error)
  }
}
