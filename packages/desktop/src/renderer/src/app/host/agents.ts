import type { AgentChangeResult, AgentFileText, LaunchAgents } from '@floti/core/types'
import type { HostConnection, HostSubscription } from '../../../../shared/host/client'
import { agentProblemFromHost, launchAgentsFromHost } from '../../../../shared/host/launch'
import type * as P from '../../../../shared/host/protocol'
import type { HostReach } from './history'
import type { HostAdapter } from './router'

/**
 * A host's agents: what a launcher offers and what the Agents page lists,
 * reads and edits. The window asks over its own connection, and the host
 * answers from its agents folder as it reads now. The agent backends come
 * from the listing (or, from a host before 4.7, its welcome), narrowed to
 * those the host has: the host lists every adapter it has. A host since
 * 4.15 says which it found in the listing, from the disk alone; an older one
 * is asked `setup:status`, which runs every agent CLI, and one that cannot
 * say keeps them all.
 *
 * A launcher lists the programs as it opens, so a listing never waits on a
 * CLI: the last answer is kept and given at once, and each ask reads it again
 * behind. When that read differs from what was given, `agents:changed` is
 * told (with no names) so an open launcher asks again and shows it. Each
 * connection reads it as it is made, so the first ask after one waits only
 * on that read, and a change to the agents folder reads it again.
 *
 * The host watches its agents folder only while a client listens on
 * `agents:changed`, so the subscription is held only while the window has a
 * listener, and made again on each connection while it does.
 */
export function createAgentsAdapter(link: HostReach, log: (line: string) => void = () => undefined): HostAdapter {
  const host = (): Promise<HostConnection> => link.connection()
  const listeners = new Set<(change: { names: string[] }) => void>()
  let connection: HostConnection | null = null
  let subscription: HostSubscription | null = null
  /** The last listing read, given to an ask at once. */
  let kept: { agents: LaunchAgents; text: string } | null = null
  /** The read in flight, which an ask with nothing kept waits on. */
  let reading: Promise<LaunchAgents> | null = null
  /** Which read is the newest, so an answer that lands after a later one is dropped. */
  let reads = 0

  const tell = (names: string[]): void => {
    for (const listener of listeners) listener({ names: [...names] })
  }

  const list = async (): Promise<LaunchAgents> => {
    const connection = await host()
    const listing = await connection.request('agents:list', null)
    if (listing.found !== undefined && listing.found !== null) {
      return launchAgentsFromHost(listing, connection.welcome.backends)
    }
    // A host before 4.15 says what it has only through setup, which runs
    // every agent CLI.
    const setup = await connection.request('setup:status', null).catch((error: unknown) => {
      log(`host: setup:status failed (${(error as Error).message}); offering every agent backend`)
      return null
    })
    return launchAgentsFromHost(listing, connection.welcome.backends, setup)
  }

  /** Reads the listing again; an answer that differs from the one kept is told. */
  const read = (): Promise<LaunchAgents> => {
    const mine = ++reads
    const pending = list().then(
      (agents) => {
        if (mine === reads) {
          reading = null
          const text = JSON.stringify(agents)
          const changed = kept !== null && kept.text !== text
          kept = { agents, text }
          if (changed) tell([])
        }
        return agents
      },
      (error: unknown) => {
        if (mine === reads) reading = null
        throw error
      }
    )
    reading = pending
    return pending
  }

  /**
   * Reads behind an ask, unless a read is in flight and `afresh` is not
   * asked for (something changed since that read began). A failure keeps
   * what was kept, and is logged.
   */
  const refresh = (afresh = false): void => {
    if (reading !== null && !afresh) return
    read().catch((error: unknown) => log(`host: agents:list failed (${(error as Error).message})`))
  }

  const subscribe = (): void => {
    subscription?.unsubscribe()
    subscription = null
    if (connection === null || listeners.size === 0) return
    subscription = connection.subscribe('agents:changed', {
      event: (change) => {
        refresh(true)
        tell([...change.names])
      },
      error: (error) => log(`host: agents:changed ended (${error.message})`)
    })
  }

  link.onConnected((made) => {
    // A connection made again may reach another host: it is read afresh,
    // the kept answer given until that read lands. The first is read as it
    // is made, unless an ask's read is already on its way.
    const again = connection !== null
    connection = made
    subscribe()
    refresh(again)
  })

  return {
    requests: {
      'agents:list': async (): Promise<LaunchAgents> => {
        if (kept === null) return reading ?? read()
        refresh()
        return kept.agents
      },
      'agents:read': async ({ name }) => agentFileFromHost(await (await host()).request('agents:read', { name })),
      'agents:write': async ({ name, text, expectedHash, renameFrom }) =>
        agentChangeFromHost(
          await (await host()).request('agents:write', { name, text, expectedHash, renameFrom })
        ),
      'agents:delete': async ({ name, expectedHash }) =>
        agentChangeFromHost(await (await host()).request('agents:delete', { name, expectedHash })),
      'agents:restore': async ({ name }) =>
        agentChangeFromHost(await (await host()).request('agents:restore', { name })),
      'agents:addShipped': async ({ name }) =>
        agentChangeFromHost(await (await host()).request('agents:addShipped', { name }))
    },
    events: {
      'agents:changed': (listener) => {
        listeners.add(listener)
        if (listeners.size === 1) {
          if (connection === null) void host().catch(() => undefined)
          else subscribe()
        }
        return () => {
          listeners.delete(listener)
          if (listeners.size === 0) subscribe()
        }
      }
    }
  }
}

function agentFileFromHost(file: P.AgentFile): AgentFileText {
  return {
    name: file.name,
    file: file.file,
    text: file.text,
    hash: file.hash,
    problems: file.problems.map(agentProblemFromHost)
  }
}

function agentChangeFromHost(change: P.AgentChange): AgentChangeResult {
  return {
    changed: change.changed,
    file: change.file === null ? null : agentFileFromHost(change.file),
    refusal: change.refusal,
    problems: change.problems.map(agentProblemFromHost),
    conflict:
      change.conflict === null
        ? null
        : { onDiskHash: change.conflict.onDiskHash, onDiskText: change.conflict.onDiskText }
  }
}
