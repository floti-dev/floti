import {
  AGENT_FIXES,
  agentHasTestedRange,
  WALKTHROUGH_STEPS,
  type AgentSetup,
  type AppSettings,
  type Walkthrough,
  type WalkthroughStep
} from '@floti/core/types'
import type { WalkthroughAgent } from '@floti/ui'

/**
 * What the walkthrough's two windows share: how an agent's own check reads as
 * a row, and the step each move goes to.
 */

/**
 * An agent's row, from what the host's check answered: installed when its
 * version command ran, signed in as its sign-in artefacts say. The check never
 * opens one, and a sign-in it cannot tell stays Unknown. `windows` picks the
 * install line for this PC; an agent Floti knows no install or sign-in line
 * for offers none, and Locate… still finds its program. A version outside its
 * backend's tested range is installed, and says so.
 */
export function agentRow(agent: AgentSetup, windows: boolean): WalkthroughAgent {
  const fix = AGENT_FIXES[agent.id]
  const installed = agent.path !== null && agent.version !== null
  const command = fix?.command ?? agent.id
  return {
    id: agent.id,
    name: agent.name,
    version: installed ? versionLine(agent.semver ?? agent.version ?? '', command) : null,
    installed,
    signedIn: !installed ? 'unknown' : agent.auth === 'authenticated' ? true : agent.auth === 'unauthenticated' ? false : 'unknown',
    untested: installed && agentHasTestedRange(agent) && !agent.tested,
    install: fix === undefined ? null : windows ? fix.install.windows : fix.install.posix,
    login: fix?.login ?? null
  }
}

/** `claude 2.1.319`: the program and the version, however the version command worded it. */
function versionLine(version: string, command: string): string {
  const bare = version.trim().split(/\s+/)[0] ?? ''
  return bare === '' ? command : `${command} ${bare}`
}

/** The last step: 5, the tour in the shell. */
const LAST_STEP = WALKTHROUGH_STEPS[WALKTHROUGH_STEPS.length - 1]!

/** The step after `step`, or the step before it. */
export function stepAfter(step: WalkthroughStep): WalkthroughStep {
  return step >= LAST_STEP ? LAST_STEP : ((step + 1) as WalkthroughStep)
}
export function stepBefore(step: WalkthroughStep): WalkthroughStep {
  return step <= 1 ? 1 : ((step - 1) as WalkthroughStep)
}

/** The walkthrough at `step`, keeping the workspace it chose. */
export function atStep(current: Walkthrough | null, step: WalkthroughStep): Walkthrough {
  return { step, workspace: current?.workspace ?? null }
}

/** The patch that leaves the walkthrough, done: it shows again only from Settings. */
export const WALKTHROUGH_DONE: Pick<AppSettings, 'walkthrough'> = { walkthrough: null }
