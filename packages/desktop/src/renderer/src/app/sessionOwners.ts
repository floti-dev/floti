import { useMemo } from 'react'
import {
  fromSaved,
  hostOf,
  LOCAL_HOST_KEY,
  sessionRef,
  type KeptArtifact,
  type PanelRef,
  type RestoreOffer,
  type SavedPaneLayout,
  type SessionActivityState,
  type SessionRecord,
  type SessionRef
} from '@floti/core/types'
import { ownerName, type EarlierTabs } from './keptArrangements'
import type { HostWorkspace } from './useHostWorkspaces'

/** The sessions the window knows, for what each one's arrangement is kept by. */
export interface OwnersDeps {
  sessions: readonly SessionRecord[]
  activity: ReadonlyMap<number, SessionActivityState>
  byHost: ReadonlyMap<string, Pick<HostWorkspace, 'sessions' | 'activity' | 'listed'>>
  /** `AppSettings.paneLayout`: the tabs of an earlier build. */
  saved: SavedPaneLayout | null
  /** The artifacts each host keeps. */
  artifacts: ReadonlyMap<string, readonly KeptArtifact[]>
  /** Whether this PC has said which artifacts it keeps, or that it cannot. */
  artifactsAnswered: boolean
  /** What a crash took, whose panels are kept too. */
  lost: RestoreOffer | null
  /** Whether this PC's sessions, settings and restore offer have all been read. */
  read: boolean
}

export interface SessionOwners {
  ownerOf: (session: SessionRef) => string
  sessionOf: (host: string, owner: string) => SessionRef | null
  earlier: EarlierTabs | null
}

/** Whether a session made an artifact's newest version, under the number it has now or one it had before. */
export const isMadeBy = (artifact: Pick<KeptArtifact, 'session' | 'thread'>, session: { id: number; thread?: string }): boolean =>
  artifact.session === session.id || (artifact.thread !== undefined && artifact.thread === session.thread)

/** A path to compare with another: a folder is spelled as whoever started the session typed it, and a file as it was found. */
export const spelled = (path: string): string => (/^[a-z]:/i.test(path) ? path.replaceAll('/', '\\').toLowerCase() : path)

/** How much `ref` is this session's by itself: an artifact it made, or a file in its folder by how deep that is. */
export function claimOf(ref: PanelRef, session: { id: number; cwd: string; thread?: string }, artifacts: readonly KeptArtifact[]): number {
  if (ref.kind === 'artifact') {
    const made = artifacts.find(({ id }) => id === ref.artifact)
    return made !== undefined && isMadeBy(made, session) ? 1 : 0
  }
  if (ref.kind !== 'file') return 0
  const folder = session.cwd.replace(/[\\/]+$/, '')
  return /[\\/]/.test(ref.path.charAt(folder.length)) && spelled(ref.path).startsWith(spelled(folder)) ? folder.length : 0
}

/** Names each session's arrangement by the conversation it is in, and finds the session by that name again. */
export function useSessionOwners({ sessions, activity, byHost, saved, artifacts, artifactsAnswered, lost, read }: OwnersDeps): SessionOwners {
  const names = useMemo(() => {
    const named = (records: readonly SessionRecord[], states: ReadonlyMap<number, SessionActivityState>): Map<number, string> =>
      new Map(records.map(({ id, claudeSessionId }) => [id, ownerName(id, states.get(id)?.claudeSessionId ?? claudeSessionId)]))
    return new Map([
      [LOCAL_HOST_KEY, named(sessions, activity)],
      ...[...byHost].map(([host, work]) => [host, named(work.sessions, work.activity)] as const)
    ])
  }, [sessions, activity, byHost])

  return useMemo(() => {
    const ownerOf = (session: SessionRef): string => names.get(hostOf(session))?.get(session.id) ?? ownerName(session.id, null)
    return {
      ownerOf,
      sessionOf: (host, owner) => {
        const there = [...(names.get(host) ?? [])]
        // Kept before it was in a conversation, it may be in one now.
        const found = there.find(([, name]) => name === owner) ?? there.find(([id]) => ownerName(id, null) === owner)
        return found === undefined ? null : sessionRef(found[0], host)
      },
      earlier: read
        ? {
            saved,
            isWaiting: !artifactsAnswered && fromSaved(saved).groups.some(({ tabs }) => tabs.some(({ kind }) => kind === 'artifact')),
            claimOf: (ref, session) => {
              const host = hostOf(session)
              const there = host === LOCAL_HOST_KEY ? sessions : (byHost.get(host)?.sessions ?? [])
              const record = there.find(({ id }) => id === session.id) ?? lost?.sessions.find(({ id }) => host === LOCAL_HOST_KEY && id === session.id)
              return record === undefined || hostOf(ref) !== host ? 0 : claimOf(ref, record, artifacts.get(host) ?? [])
            },
            ownerOf: (session) => {
              const host = hostOf(session)
              const name = names.get(host)?.get(session.id)
              if (name !== undefined) return name
              // A host that has not been reached may still have it. One lost to a crash comes back from the offer.
              if (host !== LOCAL_HOST_KEY) return byHost.get(host)?.listed === true ? null : ownerName(session.id, null)
              const back = lost?.sessions.find(({ id }) => id === session.id)
              return back === undefined ? null : ownerName(back.id, back.conversationId)
            }
          }
        : null
    }
  }, [names, sessions, byHost, saved, artifacts, artifactsAnswered, lost, read])
}
