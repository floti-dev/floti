import type {
  EffectiveView,
  SessionCommand,
  Welcome
} from '../../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { HostRuntime, HostSession } from '../../runtime/types'

/** A command or a skill the session has. */
export type Command = Readonly<SessionCommand>

/** Whether a host lists a session's commands itself: from 4.21 on. */
export function hostListsCommands({ protocol: { major, minor } }: Pick<Welcome, 'protocol'>): boolean {
  return major > 4 || (major === 4 && minor >= 21)
}

/** The start of a command's name when `draft` is that and nothing else yet, or null. */
export function commandTyped(draft: string): string | null {
  return /^\/(\S*)$/.exec(draft)?.[1] ?? null
}

/** Those `typed` could become: the names that begin with it, then those that have it, each in the order they came. */
export function matching(commands: readonly Command[], typed: string): readonly Command[] {
  const wanted = typed.toLowerCase()
  const at = (command: Command) => command.name.toLowerCase().indexOf(wanted)
  return [...commands.filter((command) => at(command) === 0), ...commands.filter((command) => at(command) > 0)]
}

/** The command `text` gives the session, with or without more after its name, or null. */
export function commandIn(commands: readonly Command[], text: string): Command | null {
  const name = /^\s*\/(\S+)/.exec(text)?.[1]
  return commands.find((command) => command.name === name) ?? null
}

/** What a view lists, A to Z. */
export function commandsOf({ commands, skills }: Pick<EffectiveView, 'commands' | 'skills'>): readonly Command[] {
  const byName = new Map<string, Command>()
  for (const { invocation, description } of [...commands, ...skills]) {
    if (!byName.has(invocation)) byName.set(invocation, { name: invocation, description, opensScreen: false })
  }
  return [...byName.values()].sort((a, b) => a.name.localeCompare(b.name))
}

/** What the session takes, the best first, as its host says. */
export function readCommands(
  host: Pick<HostRuntime, 'request' | 'state'>,
  session: Pick<HostSession, 'id' | 'folder' | 'backend'>
): Promise<readonly Command[]> {
  const state = host.state.get()
  return state.state === 'online' && !hostListsCommands(state.welcome)
    ? readFiles(host, session)
    : host.request('session:commands', { hostSessionId: session.id })
}

/** What a host before 4.21 says the session was given: by its profile, or else by its folder. */
async function readFiles(
  host: Pick<HostRuntime, 'request'>,
  { id, folder, backend }: Pick<HostSession, 'id' | 'folder' | 'backend'>
): Promise<readonly Command[]> {
  const ask = (profileId: number | null) =>
    host.request('config:effective', { profileId, cwd: profileId === null ? folder : null, overlays: [], backend })
  const records = await host.request('session:list', null)
  const profileId = records.find((record) => record.id === id)?.profileId ?? null
  // The profile may have been deleted since the session began.
  return commandsOf(profileId === null ? await ask(null) : await ask(profileId).catch(() => ask(null)))
}
