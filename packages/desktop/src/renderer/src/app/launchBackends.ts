import type { InstalledBackend } from '@floti/core/types'
import { sessionBackends } from '@floti/ui'

/** What one host offers a start: its installed agent CLIs, and the one a start that names none runs on. */
export interface LaunchBackends {
  /** In the host's order. */
  backends: readonly InstalledBackend[]
  /** By the host's order and what is ready now; absent from a host before protocol 4.11. */
  startsOn?: string
}

/**
 * What a host's `+` and a project page's Start offer: its installed agent
 * CLIs, the one a start that names none runs on first. That is the host's
 * own pick where it names one, which is its order and what is ready now;
 * from a host that does not say, `defaultBackend`, its setting. Nothing while
 * the host has not been read.
 */
export function startOrder(read: LaunchBackends | undefined, defaultBackend: string): InstalledBackend[] {
  return sessionBackends(read?.backends ?? [], read?.startsOn ?? defaultBackend)
}
