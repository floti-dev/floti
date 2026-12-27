import { createContext, type ReactNode, use, useEffect, useState, useSyncExternalStore } from 'react'
import type { Host, HostFacts, HostId, HostRuntime, HostSession, HostSessions, HostState, HostsRuntime, Store } from '../runtime/types'
import type { HostNow } from './home'

const HostsContext = createContext<HostsRuntime | null>(null)

/** Gives what is in it the app's hosts. */
export function HostsProvider({ hosts, children }: { hosts: HostsRuntime; children: ReactNode }) {
  return <HostsContext value={hosts}>{children}</HostsContext>
}

/** The app's hosts. A screen reads them, and never the core. */
export function useHosts(): HostsRuntime {
  const hosts = use(HostsContext)
  if (!hosts) throw new Error('useHosts is called outside HostsProvider')
  return hosts
}

/** What `store` holds, drawn again at each change. */
export function useStore<T>(store: Store<T>): T {
  return useSyncExternalStore(store.subscribe, store.get)
}

const NO_HOST: Store<null> = { get: () => null, subscribe: () => () => {} }

/** One host, or null for one the user has removed. */
export function useHost(id: HostId): HostRuntime | null {
  const hosts = useHosts()
  useStore(hosts.hosts)
  return hosts.get(id) ?? null
}

/** A host's name and address, or null for one the user has removed. */
export function useHostDetails(host: HostRuntime | null): Host | null {
  return useStore<Host | null>(host?.host ?? NO_HOST)
}

export function useHostState(host: HostRuntime | null): HostState | null {
  return useStore<HostState | null>(host?.state ?? NO_HOST)
}

/** What a host leaves to show of it, or null until it has once been connected. */
export function useHostFacts(host: HostRuntime | null): HostFacts | null {
  return useStore<HostFacts | null>(host?.facts ?? NO_HOST)
}

/** How often a shown page asks which way a host is connected: nothing tells. */
const LOOK_EVERY = 2_000

/** Whether a relay passes a host's connection on now. */
export function useRelayed(host: HostRuntime): boolean {
  const state = useStore(host.state)
  const [relayed, setRelayed] = useState(() => host.relayed())
  useEffect(() => {
    const look = () => setRelayed(host.relayed())
    look()
    const timer = setInterval(look, LOOK_EVERY)
    return () => clearInterval(timer)
  }, [host, state])
  return relayed
}

/** One session of a host, or null once it has ended. */
export function useHostSession(host: HostRuntime | null, sessionId: number): HostSession | null {
  const sessions = useStore<HostSessions | null>(host?.sessions ?? NO_HOST)
  return sessions?.list.find(({ id }) => id === sessionId) ?? null
}

/** A session of a host that crashed, or null once it is resumed or dismissed. */
export function useCrashed(host: HostRuntime, sessionId: number): HostSession | null {
  return useStore(host.sessions).crashed?.find(({ id }) => id === sessionId) ?? null
}

/** Every host with its state, its sessions and its terminals, drawn again when any of them changes. */
export function useHostsNow(): readonly HostNow[] {
  const hosts = useHosts()
  const [store] = useState(() => allOf(hosts))
  return useStore(store)
}

function allOf({ hosts }: HostsRuntime): Store<readonly HostNow[]> {
  let last: readonly HostNow[] = []
  return {
    get() {
      const now = hosts.get().map((runtime, index) => {
        const next = { host: runtime.host.get(), state: runtime.state.get(), sessions: runtime.sessions.get(), terminals: runtime.terminals.get(), panels: runtime.panels.get() }
        const held = last[index]
        const same =
          held?.host === next.host &&
          held.state === next.state &&
          held.sessions === next.sessions &&
          held.terminals === next.terminals &&
          held.panels === next.panels
        return same ? held : next
      })
      if (now.length !== last.length || now.some((each, index) => each !== last[index])) last = now
      return last
    },
    subscribe(listener) {
      let each: (() => void)[] = []
      const follow = () => {
        for (const stop of each) stop()
        each = hosts.get().flatMap(({ host, state, sessions, terminals, panels }) => [
          host.subscribe(listener),
          state.subscribe(listener),
          sessions.subscribe(listener),
          terminals.subscribe(listener),
          panels.subscribe(listener)
        ])
      }
      follow()
      const stopFollowing = hosts.subscribe(() => {
        follow()
        listener()
      })
      return () => {
        stopFollowing()
        for (const stop of each) stop()
      }
    }
  }
}

/** The time, told again every `everyMs`. */
export function useNow(everyMs: number): number {
  const [now, setNow] = useState(Date.now)
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), everyMs)
    return () => clearInterval(timer)
  }, [everyMs])
  return now
}
