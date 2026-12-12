import type { AgentProblem, BadAgent, InstalledBackend, LaunchAgent, LaunchAgents } from '@floti/core/types'
import type { LaunchSessionRequest } from '../ipc'
import { CLAUDE_CODE_BACKEND } from './backend'
import type * as P from './protocol'

/**
 * A launcher's request as the host takes it. A session started as no agent
 * runs on Claude Code unless the launcher chose a backend, named rather than
 * left to the host's default, which a host before this one had as the user's
 * shell; one started as an agent runs on the agent's own first backend unless
 * the launcher chose one, which the host checks the agent allows.
 */
export function launchRequestToHost(req: LaunchSessionRequest): P.LaunchSessionRequest {
  const agent = req.agent ?? null
  return {
    cwd: req.cwd,
    projectPath: req.projectPath ?? null,
    name: req.name ?? null,
    profileId: req.profileId,
    permissionMode: req.permissionMode,
    resume: req.resume,
    backend: req.backend ?? (agent === null ? CLAUDE_CODE_BACKEND : null),
    ...(agent === null ? {} : { agent }),
    ...(req.chosen === undefined ? {} : { chosen: req.chosen }),
    cols: req.cols,
    rows: req.rows
  }
}

/**
 * What a host's backends are to a launcher: its agent backends, the ones
 * that do more than run a command line, in its order, each with the models,
 * effort levels and Auto its descriptor offers, and whether its sandbox runs
 * what stays in the workspace unasked.
 */
export function installedBackends(backends: readonly P.BackendDescriptor[]): InstalledBackend[] {
  return backends
    .filter((backend) => backend.features.some((feature) => feature !== 'run'))
    .map((backend) => ({
      id: backend.id,
      name: backend.name,
      models: [...backend.models],
      efforts: [...backend.efforts],
      ...(Object.keys(backend.modelEfforts).length === 0 ? {} : { modelEfforts: modelEfforts(backend.modelEfforts) }),
      auto: backend.auto,
      sandboxRunsWorkspaceActions: backend.sandboxRunsWorkspaceActions,
      ...(backend.resumeCommand === null ? {} : { resumeCommand: backend.resumeCommand })
    }))
}

/** Each model's levels, as the descriptor lists them. */
function modelEfforts(byModel: P.BackendDescriptor['modelEfforts']): Record<string, string[]> {
  const out: Record<string, string[]> = {}
  for (const [model, levels] of Object.entries(byModel)) if (levels !== undefined) out[model] = [...levels]
  return out
}

/** The name of the agent a start without one gets. */
const DEFAULT_AGENT = 'default'

/**
 * A host's agents as a launcher offers them. The default the host makes from
 * its backends (no file) is what a start without an agent gets, so it is not
 * offered: No agent is that. A `default.md` the user wrote is an agent like
 * any other, and so is a shipped agent a host serves with no folder.
 */
export function launchAgentsFromHost(
  listing: P.AgentsListing,
  backends: readonly P.BackendDescriptor[]
): LaunchAgents {
  return {
    agents: listing.agents
      .filter((agent) => agent.file !== null || agent.name !== DEFAULT_AGENT)
      .map(launchAgentFromHost),
    bad: listing.bad.map(badAgentFromHost),
    // A host from 4.7 lists its backends as they are now (an agent CLI
    // updated since the connection was made); an older one's welcome stands.
    backends: installedBackends(listing.installed ?? backends),
    folder: listing.folder,
    readOnly: listing.readOnly,
    shipped: listing.shipped.map(({ name, description }) => ({ name, description }))
  }
}

function launchAgentFromHost(agent: P.AgentSummary): LaunchAgent {
  const { fields } = agent
  return {
    name: agent.name,
    description: agent.description,
    file: agent.file,
    backends: agent.backends,
    listedBackends: fields.backends,
    models: present(fields.models),
    efforts: present(fields.efforts),
    permission: fields.permission,
    profile: fields.profile,
    hash: agent.hash,
    allowedTools: fields.allowedTools,
    disallowedTools: fields.disallowedTools,
    worktree: agent.worktree,
    canStart: agent.canStart,
    cannotRun: agent.cannotRun,
    command: fields.command
  }
}

/** `map` without the keys the protocol's optional values leave unset. */
function present<T>(map: { [key: string]: T | undefined }): Record<string, T> {
  const kept: Record<string, T> = {}
  for (const [key, value] of Object.entries(map)) if (value !== undefined) kept[key] = value
  return kept
}

/** A host's problem with an agent file, naming its backend only where the host did. */
export function agentProblemFromHost({ field, line, message, backend }: P.AgentProblem): AgentProblem {
  return backend === undefined ? { field, line, message } : { field, line, message, backend }
}

function badAgentFromHost(bad: P.BadAgentFile): BadAgent {
  return {
    name: bad.name,
    file: bad.file,
    problem: bad.problems.map((problem) => problem.message).join('; '),
    problems: bad.problems.map(agentProblemFromHost),
    hash: bad.hash
  }
}
