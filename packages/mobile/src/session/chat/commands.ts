import type { EffectiveView } from '../../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { HostRuntime, HostSession } from '../../runtime/types'

/** A command or a skill the session has. */
export interface Command {
  /** What is typed for it, without the slash. */
  readonly name: string
  readonly description: string | null
}

/** The start of a command's name when `draft` is that and nothing else yet, or null. */
export function commandTyped(draft: string): string | null {
  return /^\/(\S*)$/.exec(draft)?.[1] ?? null
}

/** Those `typed` could become: the names that begin with it, then those that have it. */
export function matching(commands: readonly Command[], typed: string): readonly Command[] {
  const wanted = typed.toLowerCase()
  const at = (command: Command) => command.name.toLowerCase().indexOf(wanted)
  return [...commands.filter((command) => at(command) === 0), ...commands.filter((command) => at(command) > 0)]
}

export function commandsOf({ commands, skills }: Pick<EffectiveView, 'commands' | 'skills'>): readonly Command[] {
  const byName = new Map<string, Command>()
  for (const { invocation, description } of [...commands, ...skills]) {
    if (!byName.has(invocation)) byName.set(invocation, { name: invocation, description })
  }
  return [...byName.values()].sort((a, b) => a.name.localeCompare(b.name))
}

/** Reads what the session was given: by its profile, or else by its folder. */
export async function readCommands(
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
