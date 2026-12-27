import type {
  BackendId,
  EffectiveView,
  RequestChannels,
  SessionCommand,
  Welcome
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { ChatHost } from './host'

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

const namesOf = ({ name, aliases }: Command) => [name, ...aliases]

/** Those `typed` could become: the ones with a name or an alias that begins with it, then those with one that has it, each in the order they came. */
export function matching(commands: readonly Command[], typed: string): readonly Command[] {
  const wanted = typed.toLowerCase()
  const some = (test: (name: string) => boolean) => (command: Command) => namesOf(command).some((name) => test(name.toLowerCase()))
  const begins = some((name) => name.startsWith(wanted))
  const has = some((name) => name.includes(wanted))
  return [...commands.filter(begins), ...commands.filter((command) => has(command) && !begins(command))]
}

/** The command `text` gives the session by its name or an alias, with or without more after it, or null. */
export function commandIn(commands: readonly Command[], text: string): Command | null {
  const name = /^\s*\/(\S+)/.exec(text)?.[1]
  return name === undefined ? null : (commands.find((command) => namesOf(command).includes(name)) ?? null)
}

/** What a view lists, A to Z. */
export function commandsOf({ commands, skills }: Pick<EffectiveView, 'commands' | 'skills'>): readonly Command[] {
  const byName = new Map<string, Command>()
  for (const { invocation, description } of [...commands, ...skills]) {
    if (!byName.has(invocation)) byName.set(invocation, { name: invocation, aliases: [], description, opensScreen: false })
  }
  return [...byName.values()].sort((a, b) => a.name.localeCompare(b.name))
}

/** The host that is asked, on the connection there is: an older one says it in the last two alone. */
export interface CommandsHost {
  readonly state: ChatHost['state']
  request<C extends 'session:commands' | 'session:list' | 'config:effective'>(
    channel: C,
    payload: RequestChannels[C]['request']
  ): Promise<RequestChannels[C]['response']>
}

/** The session whose commands are asked for. */
export interface CommandsOf {
  readonly id: number
  readonly folder: string
  readonly backend: BackendId
}

/** What the session takes, the best first, as its host says. */
export function readCommands(host: CommandsHost, session: CommandsOf): Promise<readonly Command[]> {
  const state = host.state.get()
  return state.state === 'online' && !hostListsCommands(state.welcome)
    ? readFiles(host, session)
    : host.request('session:commands', { hostSessionId: session.id })
}

/** What a host before 4.21 says the session was given: by its profile, or else by its folder. */
async function readFiles(host: CommandsHost, { id, folder, backend }: CommandsOf): Promise<readonly Command[]> {
  const ask = (profileId: number | null) =>
    host.request('config:effective', { profileId, cwd: profileId === null ? folder : null, overlays: [], backend })
  const records = await host.request('session:list', null)
  const profileId = records.find((record) => record.id === id)?.profileId ?? null
  // The profile may have been deleted since the session began.
  return commandsOf(profileId === null ? await ask(null) : await ask(profileId).catch(() => ask(null)))
}
