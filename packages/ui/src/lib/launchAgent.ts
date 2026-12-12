import {
  PLAIN_BACKEND,
  profileChoices,
  type BadAgent,
  type EffortLevel,
  type InstalledBackend,
  type LaunchAgent,
  type LaunchAgents,
  type PermissionMode,
  type Profile,
  type Project
} from '@floti/core/types'

/**
 * Starting a session as an agent: what the launchers' pickers show once an
 * agent is picked, and what the agent asks of the folder.
 *
 * **An agent fills the pickers nobody touched.** Its model and effort for the
 * backend, its permission and its profile become the values shown, and each
 * stays the person's to change before starting; a picker the person already
 * changed keeps their choice, and picking another agent changes only the
 * untouched ones. A profile picked beside an agent wins over the agent's.
 * What is shown is exactly what is sent.
 *
 * **The pickers offer what the chosen backend takes** (B18): its models and
 * effort levels from its descriptor, and the five modes plus Auto where it has
 * Auto. A value the backend refuses (an effort level it lacks, Auto on one
 * without it) is shown as Default and sent as none; a model it does not list
 * is kept and added to the list, since the host passes any model on. With no
 * descriptor (a host that has listed no backends) the pickers offer Default
 * and the five modes only: no model, effort or Auto is assumed.
 *
 * **A profile gives only the chosen backend's model and effort.** It keeps
 * each backend's under its id, so a launch on Codex takes the profile's Codex
 * choices, or Codex's defaults when it has none, and never its Claude Code
 * ones (`profileChoices`).
 *
 * **A conversation reopens on the backend that recorded it.** Picking one
 * locks the backend (`resumeBackend`), and the model, effort and modes
 * shown are that backend's.
 *
 * **An agent file with a command line runs as a plain tab** (B3): on the
 * host's plain backend, with no profile, model, effort or mode to choose.
 */

/** A permission mode the picker offers, with what it is called there. */
export interface ModeChoice {
  mode: PermissionMode
  label: string
}

/**
 * The modes every backend offers, defined by what happens to an action no
 * rule names, in the order the picker lists them.
 */
export const MODE_CHOICES: readonly ModeChoice[] = [
  { mode: 'plan', label: 'Plan' },
  { mode: 'manual', label: 'Ask' },
  { mode: 'acceptEdits', label: 'Accept edits' },
  { mode: 'dontAsk', label: 'Don’t ask' },
  { mode: 'bypassPermissions', label: 'Bypass' }
]

/** Auto, offered after the five for a backend whose own judge decides. */
export const AUTO_CHOICE: ModeChoice = { mode: 'auto', label: 'Auto' }

/** The modes a launch on `backend` offers: the five, then Auto where it has it. */
export function modeChoices(backend: InstalledBackend | null): readonly ModeChoice[] {
  return backend?.auto === true ? [...MODE_CHOICES, AUTO_CHOICE] : MODE_CHOICES
}

/**
 * A picker the person changed, with its value; absent while it follows the
 * folder or the agent. A model or effort is chosen on one backend and holds
 * only there: on another the pickers show that backend's.
 */
export interface Touched {
  profile?: { id: number | null }
  mode?: { mode: PermissionMode | null }
  model?: { model: string | null; backend: string | null }
  effort?: { effort: EffortLevel | null; backend: string | null }
  backend?: { id: string }
}

/** Which pickers' values are the agent's, in the order the note names them. */
export type AgentField = 'model' | 'effort' | 'permissions' | 'profile'

/** What a launch would start with, as the pickers show it. */
export interface ResolvedLaunch {
  backend: string | null
  /** The backends the Backend picker offers: the agent's, or every installed one. */
  backends: readonly InstalledBackend[]
  profile: Profile | null
  model: string | null
  effort: EffortLevel | null
  mode: PermissionMode | null
  /** The pickers whose value came from the agent and nobody changed. */
  fromAgent: readonly AgentField[]
  /** The models the Model picker offers besides Default: the backend's, and the one shown when it lists none such. */
  models: readonly string[]
  /** The effort levels the Effort picker offers besides Default: the chosen model's, else the backend's. */
  efforts: readonly EffortLevel[]
  /** The modes the Permissions picker offers besides Default. */
  modes: readonly ModeChoice[]
  /** The command line the agent runs as a plain tab, when it is one; null otherwise. */
  command: string | null
}

/**
 * The agent CLI a launch that names none runs on, in the host's order: the
 * default agent CLI (`defaultBackend`) where `installed` has it, else the
 * first installed. Null while the host has listed none.
 */
export function defaultLaunchBackend(
  installed: readonly InstalledBackend[],
  defaultBackend: string | null
): InstalledBackend | null {
  const wanted = defaultBackend?.toLowerCase()
  return installed.find((each) => each.id.toLowerCase() === wanted) ?? installed[0] ?? null
}

/**
 * The values a launch in a folder shows: the person's choices, then the
 * agent's, then the folder's profile's, narrowed to what the backend chosen
 * takes. The backend is the person's, then the profile's where the agent
 * allows it, then the default agent CLI (`defaultBackend`) with no agent,
 * then the first offered: a default the host does not have falls through.
 */
export function resolveLaunch(options: {
  agent: LaunchAgent | null
  installed: readonly InstalledBackend[]
  profiles: readonly Profile[]
  /** The profile the folder starts with (`profileFor`). */
  folderProfile: Profile | null
  touched: Touched
  /** The default agent CLI's backend id (the `defaultBackend` setting); null for none. */
  defaultBackend: string | null
  /**
   * The backend that recorded the conversation picked to reopen, which the
   * launch runs on whatever else is chosen; absent for a new session.
   */
  resumeBackend?: string | null
}): ResolvedLaunch {
  const { agent, installed, profiles, folderProfile, touched, defaultBackend } = options
  const resumeBackend = options.resumeBackend ?? null
  if (agent?.command != null) return plainTab(agent.command)
  const unknown = (id: string): InstalledBackend => ({ id, name: id, models: [], efforts: [], auto: false })
  const byId = (id: string): InstalledBackend =>
    installed.find((backend) => backend.id.toLowerCase() === id.toLowerCase()) ?? unknown(id)
  const backends =
    resumeBackend !== null
      ? [byId(resumeBackend)]
      : agent === null
        ? installed
        : agent.backends.map(byId)
  const fromAgent: AgentField[] = []

  const agentsProfile =
    agent?.profile == null ? null : (profiles.find((each) => sameName(each.name, agent.profile ?? '')) ?? null)
  let profile: Profile | null
  if (touched.profile !== undefined) {
    profile = profiles.find((each) => each.id === touched.profile?.id) ?? null
  } else if (agentsProfile !== null) {
    profile = agentsProfile
  } else {
    profile = folderProfile
  }

  const offered = (id: string | null | undefined): string | undefined =>
    id == null ? undefined : backends.find((each) => each.id.toLowerCase() === id.toLowerCase())?.id
  const backend =
    offered(touched.backend?.id) ??
    offered(profile?.backend) ??
    (agent === null ? offered(defaultBackend) : undefined) ??
    backends[0]?.id ??
    null
  // With no descriptor (the host has listed no backends) nothing is offered
  // but Default and the five modes: no backend's lists are assumed.
  const descriptor = backends.find((each) => each.id === backend) ?? null

  // The profile's choices for this backend only: another backend's never
  // reach it.
  // With no backend listed yet the launch goes to the default agent CLI.
  const saved = profileChoices(profile, backend ?? defaultBackend)
  const onThis = (chosenOn: string | null): boolean => (chosenOn?.toLowerCase() ?? null) === (backend?.toLowerCase() ?? null)
  const touchedModel = touched.model !== undefined && onThis(touched.model.backend) ? touched.model : undefined
  const touchedEffort = touched.effort !== undefined && onThis(touched.effort.backend) ? touched.effort : undefined
  const agentsModel = agent !== null && backend !== null ? keyed(agent.models, backend) : undefined
  let model: string | null
  if (touchedModel !== undefined) model = touchedModel.model
  else if (agentsModel !== undefined) model = agentsModel
  else model = saved.model

  const efforts = effortsOf(descriptor, model)
  const agentsEffort = agent !== null && backend !== null ? keyed(agent.efforts, backend) : undefined
  let effort: EffortLevel | null
  if (touchedEffort !== undefined) effort = touchedEffort.effort
  else if (agentsEffort !== undefined) effort = agentsEffort
  else effort = saved.effort
  // A level the model lacks falls back to the profile's for this backend
  // where the model takes it, else Default.
  if (effort !== null && !efforts.includes(effort)) {
    effort = saved.effort !== null && efforts.includes(saved.effort) ? saved.effort : null
  }

  const modes = modeChoices(descriptor)
  let mode: PermissionMode | null
  if (touched.mode !== undefined) mode = touched.mode.mode
  else if (agent?.permission != null) mode = agent.permission
  else mode = profile?.permissionMode ?? null
  if (mode !== null && !modes.some((choice) => choice.mode === mode)) mode = null

  if (touchedModel === undefined && agentsModel !== undefined) fromAgent.push('model')
  if (touchedEffort === undefined && agentsEffort !== undefined && effort !== null) fromAgent.push('effort')
  if (touched.mode === undefined && agent?.permission != null && mode !== null) fromAgent.push('permissions')
  if (touched.profile === undefined && agentsProfile !== null) fromAgent.push('profile')
  const listed = descriptor?.models ?? []
  const models = model !== null && !listed.includes(model) ? [...listed, model] : listed
  return { backend, backends, profile, model, effort, mode, fromAgent, models, efforts, modes, command: null }
}

/**
 * The effort levels `model` takes on `backend`, lowest first: the model's
 * own where the descriptor names them (`modelEfforts`), the backend's
 * otherwise, and none with no descriptor.
 */
export function effortsOf(backend: InstalledBackend | null, model: string | null): readonly EffortLevel[] {
  if (backend === null) return []
  const own = model === null ? undefined : backend.modelEfforts?.[model.trim()]
  return own ?? backend.efforts
}

/** A launch of an agent file with a command line: a plain tab, with nothing to choose. */
function plainTab(command: string): ResolvedLaunch {
  return {
    backend: PLAIN_BACKEND,
    backends: [],
    profile: null,
    model: null,
    effort: null,
    mode: null,
    fromAgent: [],
    models: [],
    efforts: [],
    modes: [],
    command
  }
}

/**
 * What a launch of an agent file with a command line says before it starts:
 * it runs as a plain tab and gets none of what a session on an agent
 * backend gets.
 */
export function plainTabNote(agent: string): string {
  return `${agent} runs its command line as a plain tab: no tools, rules, history or workspace parts.`
}

/**
 * The line that says, before a launch on a backend whose sandbox decides
 * what stays inside the workspace, that those actions run unasked: in Ask
 * and Accept edits "In Ask, Codex runs commands and edits inside the
 * workspace without asking; it asks before anything leaves it.", in Don't ask
 * that they run and what leaves is refused. None in any other mode, or on a
 * backend that asks about each.
 */
export function sandboxNote(backend: InstalledBackend | null, mode: PermissionMode | null): string | null {
  if (backend?.sandboxRunsWorkspaceActions !== true) return null
  const choice = MODE_CHOICES.find((each) => each.mode === mode)
  if (choice === undefined) return null
  const inside = `In ${choice.label}, ${backend.name} runs commands and edits inside the workspace without asking;`
  if (mode === 'manual' || mode === 'acceptEdits') return `${inside} it asks before anything leaves it.`
  if (mode === 'dontAsk') return `${inside} anything that leaves it is refused.`
  return null
}

/**
 * The line under the pickers that says whose their values are: "Model,
 * effort, permissions and profile are research-lead's. Change any of them
 * before starting." None when the agent set none of them.
 */
export function agentValuesNote(agent: string, fields: readonly AgentField[]): string | null {
  if (fields.length === 0) return null
  const first = fields[0]!
  const named = listed(fields)
  const plural = fields.length > 1 || first === 'permissions'
  const change = fields.length > 1 ? 'any of them' : plural ? 'them' : 'it'
  return `${named.charAt(0).toUpperCase()}${named.slice(1)} ${plural ? 'are' : 'is'} ${agent}'s. Change ${change} before starting.`
}

/** `a`, `a and b`, `a, b and c`. */
function listed(words: readonly string[]): string {
  if (words.length <= 1) return words.join('')
  return `${words.slice(0, -1).join(', ')} and ${words.at(-1)}`
}

/** Where a session started as an agent that works in a worktree would run. */
export type WorktreePlan =
  | { kind: 'made'; folder: string; branch: string; from: string }
  | { kind: 'refused'; reason: string }

/**
 * The worktree a session called `name`, started as `agent` in `project`, is
 * made in: `<project>/.floti/worktrees/<name>` on `agent/<name>`, cut from the
 * branch the folder has checked out, as the host makes a child's. The host
 * makes the name unique; the plan says the name it starts from. Outside a git
 * repository there is none, and the start is refused. Null when the agent
 * works in the folder itself.
 */
export function worktreePlan(
  agent: LaunchAgent | null,
  project: Project,
  name: string,
  folderShown: string
): WorktreePlan | null {
  if (agent === null || !agent.worktree) return null
  if (project.git === null) {
    return {
      kind: 'refused',
      reason: `${agent.name} works in a worktree of its own, and ${folderShown} is not in a git repository. Pick a folder in one, or No agent.`
    }
  }
  const separator = project.path.includes('\\') && !project.path.includes('/') ? '\\' : '/'
  const word = worktreeName(name)
  return {
    kind: 'made',
    folder: [project.path.replace(/[\\/]+$/, ''), '.floti', 'worktrees', word].join(separator),
    branch: `agent/${word}`,
    from: project.git.branch ?? 'the commit it has checked out'
  }
}

/**
 * A worktree's one-word name, as the host makes it from the session's
 * (`word_of` in `workspace/worktrees.rs`): every character but a letter, a
 * digit or `_` a hyphen, runs of them one, none at the ends, 40 at most.
 */
function worktreeName(name: string): string {
  const word = name
    .trim()
    .replace(/[^A-Za-z0-9_]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 40)
    .replace(/-+$/, '')
  return word === '' ? 'agent' : word
}

/** One row of the Agent picker. */
export interface AgentOption {
  name: string
  /** The second line: its description, why it cannot run here, or why its file cannot be loaded. */
  detail: string
  disabled: boolean
  /** A file the host could not load, listed apart under a rule. */
  bad: boolean
}

/**
 * The Agent picker's rows after No agent: the host's agents by name, one
 * that no backend here can run disabled with the reason, then the files that
 * cannot be loaded, disabled with their problem. `hostName` names the host in
 * the reason, as "This PC" or a remote host's name.
 */
export function agentOptions(listing: LaunchAgents | null, hostName: string): AgentOption[] {
  if (listing === null) return []
  const installed = new Set(listing.backends.map((backend) => backend.id))
  const agents = listing.agents.map(
    (agent): AgentOption => ({
      name: agent.name,
      detail: agent.backends.length > 0 ? agent.description : cannotRunHere(agent, installed, hostName),
      disabled: agent.backends.length === 0,
      bad: false
    })
  )
  const bad = listing.bad.map(
    (file: BadAgent): AgentOption => ({
      name: file.name,
      detail: `Cannot be loaded: ${file.problem}`,
      disabled: true,
      bad: true
    })
  )
  return [...agents, ...bad]
}

function cannotRunHere(agent: LaunchAgent, installed: ReadonlySet<string>, hostName: string): string {
  if (agent.listedBackends.length > 0 && !agent.listedBackends.some((id) => installed.has(id))) {
    const only = listed(agent.listedBackends).replace(/ and /, ' or ')
    return `Runs only on ${only}, which ${hostName} does not have.`
  }
  return agent.cannotRun ?? `None of ${hostName}'s agent backends can run it.`
}

/** The agent of `listing` called `name`, when it can run here. */
export function runnableAgent(listing: LaunchAgents | null, name: string | null): LaunchAgent | null {
  if (listing === null || name === null) return null
  return listing.agents.find((agent) => agent.name === name && agent.backends.length > 0) ?? null
}

function sameName(a: string, b: string): boolean {
  return a.trim().toLowerCase() === b.trim().toLowerCase()
}

/** The value `map` keys by `backend`, whatever the key's case. */
function keyed<V>(map: Readonly<Record<string, V>>, backend: string): V | undefined {
  const found = Object.keys(map).find((key) => key.toLowerCase() === backend.toLowerCase())
  return found === undefined ? undefined : map[found]
}
