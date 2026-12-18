import type { AgentSetup } from '@floti/core/types'

/**
 * Why the banner for the host's default agent is up. `missing` is the only
 * kind that offers Locate: the others are not cured by picking a different
 * file.
 *
 * - `missing`: the host answered and found no program for it.
 * - `unanswered`: its program was found but did not report a version.
 *
 * A version outside the tested range has no banner: it stops nothing, and
 * Settings' agent list, `floti doctor` and `floti setup` show it.
 */
export type AgentBannerKind = 'missing' | 'unanswered'

/**
 * What the banner says for an agent, or null for nothing.
 *
 * `null` is "no answer yet" or "could not look", and a banner is never shown
 * for it: a host that cannot be reached is the host notice's to say, and
 * "nothing there" is a claim only an answer can make (CLAUDE.md).
 */
export function agentBanner(agent: AgentSetup | null): AgentBannerKind | null {
  if (agent === null) return null
  if (agent.path === null) return 'missing'
  if (agent.version === null) return 'unanswered'
  return null
}
