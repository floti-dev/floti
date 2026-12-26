import type { HostTerminals } from './terminals'

/** Every host's plain terminals as one map, for the window to draw. */
export interface OpenTerminals {
  /** By host, the same map until a host's change. */
  get(): ReadonlyMap<string, HostTerminals>
  subscribe(listener: () => void): () => void
}

interface Source {
  terminals(): HostTerminals
  onTerminals(listener: () => void): () => void
}

/** Follows each host `each` names, now and later. */
export function createOpenTerminals(each: (listener: (host: string, source: Source) => void) => void): OpenTerminals {
  let all: ReadonlyMap<string, HostTerminals> = new Map()
  const listeners = new Set<() => void>()
  each((host, source) => {
    const read = (): void => {
      all = new Map(all).set(host, source.terminals())
      for (const listener of [...listeners]) listener()
    }
    source.onTerminals(read)
    read()
  })
  return {
    get: () => all,
    subscribe: (listener) => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    }
  }
}
