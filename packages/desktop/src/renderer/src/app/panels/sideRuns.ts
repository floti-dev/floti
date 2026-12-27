import type { SessionRecord, SessionResources } from '@floti/core/types'
import type { Capsule, SideRun } from '@floti/ui'
import type { EventChannels } from '../../../../shared/host/protocol'
import { runAge } from '../sessionView'

/** What an agent runs in the background by its own means, or null where that cannot be told. */
export type Tasks = EventChannels['session:tasks']['snapshot']['tasks']

export interface RunsFrom {
  session: Pick<SessionRecord, 'id'>
  /** The commands it started, as its capsules have them. */
  commands: readonly Capsule[]
  tasks: Tasks
  /** What each session of its host holds, as far as the host was asked. */
  resources: ReadonlyMap<number, Pick<SessionResources, 'rootPid' | 'ports'>>
  clock: number
  /** Whether the file at a path has a panel on show. */
  isOpen: (path: string) => boolean
}

/** The ports a system hands out by itself: nobody opens a server on one. */
const HANDED_OUT = 49_152

const portsOf = (held: Pick<SessionResources, 'ports'> | undefined): { port: number; pid: number; process: string }[] =>
  (held?.ports ?? []).filter(({ port }) => port < HANDED_OUT)

/**
 * The commands and dev servers a session runs. A server is on the row of the
 * command that serves it, where that is known: a command child has a tree of
 * its own, and one command in the agent's own tree is the one that serves its
 * one port. Any other server has a row to itself.
 */
export function runsOf({ session, commands, tasks, resources, clock, isOpen }: RunsFrom): SideRun[] {
  const running = tasks ?? []
  const lines = running.filter(({ kind }) => kind === 'command')
  const own = resources.get(session.id)
  // An agent's helpers listen too. Without a command in the background, nothing there is a dev server.
  const served = lines.length === 0 ? [] : portsOf(own).filter(({ pid }) => pid !== own?.rootPid)
  const single = lines.length === 1 && served.length === 1 ? served[0] : undefined
  const server = (of: number, { port, process }: { port: number; process: string }): SideRun => ({
    key: `port:${String(of)}:${String(port)}`,
    name: process,
    isLine: true,
    kind: 'server',
    state: 'running',
    says: null,
    age: null,
    port: { session: of, port },
    child: null,
    output: null,
    open: false
  })
  return [
    ...commands.flatMap((command): SideRun[] => {
      const isOver = command.state === 'ended' || command.state === 'failed' || command.state === 'lost'
      const [first, ...rest] = isOver ? [] : portsOf(resources.get(command.id))
      return [
        {
          key: `child:${String(command.id)}`,
          name: command.name,
          isLine: true,
          kind: 'command',
          state: command.state,
          says: command.doing === 'running' ? null : command.doing,
          age: command.age,
          port: first === undefined ? null : { session: command.id, port: first.port },
          child: command.id,
          output: null,
          open: command.open
        },
        ...rest.map((each) => server(command.id, each))
      ]
    }),
    ...running.map(
      ({ id, kind, name, nameIsCommandLine, startedAtMs, output }): SideRun => ({
        key: `task:${id}`,
        name,
        isLine: nameIsCommandLine,
        kind,
        state: 'running',
        says: null,
        age: runAge(clock - startedAtMs),
        port: single === undefined || kind !== 'command' ? null : { session: session.id, port: single.port },
        child: null,
        output: output ?? null,
        open: output !== undefined && isOpen(output)
      })
    ),
    ...(single === undefined ? served.map((each) => server(session.id, each)) : [])
  ]
}
