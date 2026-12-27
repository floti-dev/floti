import { useEffect, useState } from 'react'
import { useHosts, useHostsNow } from '../hosts'
import type { HostNow } from '../hosts/home'
import { lastStarts } from '../native/storage'
import type { HostId, HostRuntime } from '../runtime/types'
import { type Choices, type Folder, lookForFolders, readChoices } from './choices'
import { type Draft, hostToStartOn, type LastStart, type Plan, planOf } from './draft'
import { whyFailed } from './reasons'

const NOTHING: Choices = { folders: [], roles: [], profiles: [], programs: [], startsOn: null, shells: [], shell: null, home: null }

export interface NewSession {
  readonly hosts: readonly HostNow[]
  /** The host to start on, null for the moment before the last starts are read. */
  readonly on: { readonly now: HostNow; readonly runtime: HostRuntime } | null
  readonly onHost: (id: HostId) => void
  readonly draft: Draft
  readonly setDraft: (draft: Draft) => void
  /** What the host offers, null until it has said. */
  readonly choices: Choices | null
  /** Why it has not. */
  readonly failure: string | null
  readonly plan: Plan
  /** Has the host look for its projects again. */
  readonly refreshFolders: () => void
  /** Keeps what was started, for the next time. */
  readonly keep: (folder: Folder) => void
}

/** A new session or terminal as the user is putting it together, on each host by itself: first on `asked`, where there is one. */
export function useNewSession(asked: HostId | null): NewSession {
  const runtimes = useHosts()
  const hosts = useHostsNow()
  const [last, setLast] = useState<ReadonlyMap<HostId, LastStart>>(new Map())
  const [hostId, setHostId] = useState(asked)
  const [drafts, setDrafts] = useState<ReadonlyMap<HostId, Draft>>(new Map())
  const [offered, setOffered] = useState<ReadonlyMap<HostId, Choices>>(new Map())
  const [failures, setFailures] = useState<ReadonlyMap<HostId, string>>(new Map())

  useEffect(() => {
    let shown = true
    const read = async () => {
      const all = runtimes.hosts.get()
      // One that cannot be read is a host nothing was started on.
      const starts = await Promise.all(all.map(({ id }) => lastStarts.load(id).catch(() => null)))
      if (!shown) return
      const known = new Map(all.flatMap(({ id }, index) => (starts[index] ? [[id, starts[index]] as const] : [])))
      setLast(known)
      setHostId(
        (chosen) =>
          chosen ??
          hostToStartOn(
            all.map(({ host, state }) => ({ host: host.get(), state: state.get() })),
            known
          )
      )
    }
    void read()
    return () => {
      shown = false
    }
  }, [runtimes])

  const now = hosts.find(({ host }) => host.id === hostId)
  const runtime = hostId === null ? undefined : runtimes.get(hostId)
  const welcome = now?.state.state === 'online' ? now.state.welcome : null

  useEffect(() => {
    if (!runtime || !welcome) return
    let shown = true
    readChoices(runtime, welcome).then(
      (choices) => {
        if (!shown) return
        setOffered((all) => new Map(all).set(runtime.id, choices))
        setFailures((all) => without(all, runtime.id))
      },
      (error: unknown) => {
        if (shown) setFailures((all) => new Map(all).set(runtime.id, whyFailed(error, runtime.host.get())))
      }
    )
    return () => {
      shown = false
    }
  }, [runtime, welcome])

  const choices = (hostId === null ? undefined : offered.get(hostId)) ?? null
  const draft = (hostId === null ? undefined : (drafts.get(hostId) ?? last.get(hostId)?.draft)) ?? {}
  return {
    hosts,
    on: now && runtime ? { now, runtime } : null,
    onHost: setHostId,
    draft,
    setDraft: (next) => {
      if (hostId !== null) setDrafts((all) => new Map(all).set(hostId, next))
    },
    choices,
    failure: (hostId === null ? undefined : failures.get(hostId)) ?? null,
    plan: planOf(draft, choices ?? NOTHING),
    refreshFolders: () => {
      if (!runtime) return
      lookForFolders(runtime).then(
        (folders) =>
          setOffered((all) => {
            const held = all.get(runtime.id)
            return held ? new Map(all).set(runtime.id, { ...held, folders }) : all
          }),
        // Those it found before stay.
        (error: unknown) => console.warn('Failed looking for projects:', error)
      )
    },
    keep: (folder) => {
      if (hostId === null) return
      lastStarts
        .save(hostId, { at: Date.now(), draft: { ...draft, folder } })
        .catch((error: unknown) => console.warn('Failed saving what was started:', error))
    }
  }
}

function without<T>(all: ReadonlyMap<HostId, T>, id: HostId): ReadonlyMap<HostId, T> {
  const rest = new Map(all)
  rest.delete(id)
  return rest
}
