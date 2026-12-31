import type { AgentProblem, BadAgent, InstalledBackend, LaunchAgent, LaunchAgents } from '@floti/core/types'
import type { LaunchSessionRequest } from '../ipc'
import type * as P from './protocol'

/**
 * A launcher's request as the host takes it. A backend the launcher chose is
 * named; none is sent as null, which the host resolves in its own order
 * (the profile's, its default agent CLI where installed, the first
 * installed). One started as an agent runs on the agent's own first backend
 * unless the launcher chose one, which the host checks the agent allows.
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
    backend: req.backend ?? null,
    ...(agent === null ? {} : { agent }),
    ...(req.chosen === undefined ? {} : { chosen: req.chosen }),
    cols: req.cols,
    rows: req.rows
  }
}

/**
 * What a host's backends are to a launcher: its agent backends, the ones
 * that do more than run a command line, whose CLI is installed, in its
 * order, each with the models, effort levels and Auto its descriptor offers,
 * and whether its sandbox runs what stays in the workspace unasked.
 *
 * The host lists every adapter it has, installed or not, so `present` says
 * which it has. From a host since protocol 4.15 it is the ids the listing
 * says the host found (`AgentsListing.found`, read from the disk with no
 * agent CLI run), and only those are kept. From an older host it is its
 * `setup:status`: one it reports not installed is left out, and one it
 * reports nothing for has no executable to find and always runs, as the
 * host's own launch order counts it. With neither (the host could not say)
 * every agent backend is kept.
 */
export function installedBackends(
  backends: readonly P.BackendDescriptor[],
  present: readonly string[] | P.SetupStatus | null = null
): InstalledBackend[] {
  const has = (id: string): boolean =>
    present === null ? true : isFound(present) ? present.includes(id) : (present.backends[id]?.installed ?? true)
  return backends
    .filter((backend) => backend.features.some((feature) => feature !== 'run'))
    .filter((backend) => has(backend.id))
    .map((backend) => ({
      id: backend.id,
      name: backend.name,
      models: [...backend.models],
      ...(backend.modelProviders === undefined ? {} : { modelProviders: modelProviders(backend.modelProviders) }),
      ...(backend.favoriteModels === undefined ? {} : { favoriteModels: [...backend.favoriteModels] }),
      efforts: [...backend.efforts],
      ...(Object.keys(backend.modelEfforts).length === 0 ? {} : { modelEfforts: modelEfforts(backend.modelEfforts) }),
      auto: backend.auto,
      sandboxRunsWorkspaceActions: backend.sandboxRunsWorkspaceActions,
      ...(backend.localModels ? { localModels: true } : {}),
      ...(backend.connectsProviders === true ? { connectsProviders: true } : {}),
      ...(backend.resumeCommand === null ? {} : { resumeCommand: backend.resumeCommand })
    }))
}

function isFound(present: readonly string[] | P.SetupStatus): present is readonly string[] {
  return Array.isArray(present)
}

/** Each model's provider, as the descriptor names them. */
function modelProviders(byModel: NonNullable<P.BackendDescriptor['modelProviders']>): Record<string, string> {
  const out: Record<string, string> = {}
  for (const [model, provider] of Object.entries(byModel)) if (provider !== undefined) out[model] = provider
  return out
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
 *
 * Which backends the host has comes from the listing where it says
 * (`found`, protocol 4.15), and from `setup` otherwise.
 */
export function launchAgentsFromHost(
  listing: P.AgentsListing,
  backends: readonly P.BackendDescriptor[],
  setup: P.SetupStatus | null = null
): LaunchAgents {
  return {
    agents: listing.agents
      .filter((agent) => agent.file !== null || agent.name !== DEFAULT_AGENT)
      .map(launchAgentFromHost),
    bad: listing.bad.map(badAgentFromHost),
    // A host from 4.7 lists its backends as they are now (an agent CLI
    // updated since the connection was made); an older one's welcome stands.
    backends: installedBackends(listing.installed ?? backends, listing.found ?? setup),
    ...(listing.startsOn === undefined || listing.startsOn === null ? {} : { startsOn: listing.startsOn }),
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
