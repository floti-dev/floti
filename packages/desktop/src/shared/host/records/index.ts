import type {
  AppSettings,
  CachedProject,
  DiscoveryResult,
  FilesStatus,
  GitState,
  LiveSession,
  Profile,
  ProfileDraft,
  RestorableSession,
  RestoreOffer,
  SavedPaneLayout,
  SessionActivityState,
  SessionRecord,
  SessionResources,
  SessionsOverview,
  SettingsPatch,
  WriteConfigResult
} from '@floti/core'
import type {
  AgentAuth,
  AgentSetup,
  EffectiveViewRequest,
  LaunchedProfile,
  LaunchedSession,
  ScanStatus
} from '../../ipc'
import type * as P from '../protocol'
import {
  HOST_SETTING_KEYS,
  HOST_WORKSPACE_KEYS,
  NO_PI_OPTIONS,
  profileBackend,
  profileChoices,
  type HostSettingKey,
  type HostWorkspaceKey
} from '@floti/core/types'

export {
  historyPageFromHost,
  historyQueryForHost,
  historySessionFromHost,
  historySummaryFromHost
} from './history'
export { deliveryFromHost, logFromHost, pluginFromHost, uiFromHost } from './plugins'

/**
 * The host's rows and states in the window's vocabulary. Nothing here reaches
 * Node, so main and the window's host adapters share it.
 *
 * The protocol is backend-neutral: Claude Code's session id is a
 * `conversationId` and a session names its backend. The window still speaks
 * the words it was written in (`claudeSessionId`, `hostSessionId`), so this
 * is where one becomes the other, field by field, and nowhere else.
 */

export function sessionFromHost(record: P.SessionRecord): SessionRecord {
  return {
    id: record.id,
    name: record.name,
    label: record.label,
    // Set only once its agent titled it; a protocol before 2.2 never says.
    ...(record.title == null ? {} : { title: record.title }),
    // Absent for a command child; a protocol before 4.21 never says.
    ...(record.notify == null ? {} : { notify: { ...record.notify } }),
    cwd: record.cwd,
    branch: record.branch,
    projectPath: record.projectPath,
    profileId: record.profileId,
    argv: record.argv,
    claudeSessionId: record.conversationId,
    backend: record.backend,
    status: record.status,
    startedAt: record.startedAt,
    endedAt: record.endedAt,
    durationMs: record.durationMs,
    exitCode: record.exitCode,
    // A session a person started names no parent and no agent, and the
    // window's record then has neither.
    ...(record.parentId == null ? {} : { parentId: record.parentId, parentName: record.parentName ?? null }),
    ...(record.agent == null ? {} : { agent: record.agent }),
    // Set only for a command child; a protocol before 2.1 never says.
    ...(record.command == null ? {} : { command: record.command }),
    // Set only when the host ended it; a protocol before 2.1 never says.
    ...(record.stopped === true ? { stopped: true } : {}),
    // Set once it has exited; a protocol before 2.2 never says how.
    ...(record.endedBy == null ? {} : { endedBy: record.endedBy }),
    // Set only on a stopped child kept under its parent; a protocol before 2.2 never says.
    ...(record.kept === true ? { kept: true } : {}),
    // Set only while the child has a report its next turn has not cleared.
    ...(record.lastReport == null ? {} : { lastReport: record.lastReport }),
    // Set only for a child started to keep running when its parent ends.
    ...(record.outlive === true ? { outlive: true } : {}),
    // Absent for a session launched with no mode.
    ...(record.permissionMode == null ? {} : { permissionMode: record.permissionMode }),
    // A host before protocol 2.3 never says.
    ...(record.launchedAs == null ? {} : { launchedAs: { ...record.launchedAs } }),
    // Absent for a command child; a host before protocol 4.31 never says.
    ...(record.thread == null ? {} : { thread: record.thread })
  }
}

/**
 * `record`, a session the window held running, as it ended by the host's
 * word (`session:endings`): its status, end, duration, exit code and who
 * stopped it are the host's; the rest of the row is the window's. A session
 * that ended is no longer kept and has no report.
 */
export function endedFromHost(record: SessionRecord, ending: P.SessionEnding): SessionRecord {
  const { stopped: _stopped, endedBy: _endedBy, kept: _kept, lastReport: _lastReport, ...rest } = record
  return {
    ...rest,
    status: ending.status,
    endedAt: ending.endedAt,
    durationMs: ending.durationMs,
    exitCode: ending.exitCode,
    ...(ending.stopped === true ? { stopped: true } : {}),
    ...(ending.endedBy == null ? {} : { endedBy: ending.endedBy })
  }
}

export function launchedFromHost(launched: P.LaunchedSession): LaunchedSession {
  return {
    session: sessionFromHost(launched.session),
    overlays: launched.overlays,
    composedInstructions: launched.composedInstructions,
    warnings: launched.warnings
  }
}

/** A saved profile: the protocol's and the window's are the same fields. */
export function profileFromHost(profile: P.Profile): Profile {
  return {
    id: profile.id,
    name: profile.name,
    root: profile.root,
    overlays: profile.overlays,
    access: profile.access,
    models: choicesFromHost(profile.models, profile, profile.model),
    efforts: choicesFromHost(profile.efforts, profile, profile.effort),
    permissionMode: profile.permissionMode,
    agent: profile.agent,
    mcp: profile.mcp,
    openingPrompt: profile.openingPrompt,
    pinnedOrder: profile.pinnedOrder,
    // Only the off choice is a value; null and absent both follow the setting.
    ...(profile.sessionAgents === false ? { sessionAgents: false } : {}),
    // Only the on choice is a value; null and absent are off.
    ...(profile.remoteControl === true ? { remoteControl: true } : {}),
    // Absent from a host before protocol 4.4, which runs every profile on Claude Code.
    ...(profile.backend == null ? {} : { backend: profile.backend }),
    // Absent from a host before protocol 4.40, and none of them is no options.
    ...(profile.pi == null ? {} : { pi: profile.pi }),
    createdAt: profile.createdAt,
    updatedAt: profile.updatedAt
  }
}

/**
 * A profile's choices by backend as the host sends them. A host before
 * protocol 4.10 sends none, and its one value is the profile's own backend's.
 */
function choicesFromHost<T>(
  byBackend: { [backend: string]: T | undefined } | undefined,
  profile: Pick<P.Profile, 'backend'>,
  one: T | null
): Record<string, T> {
  const kept: Record<string, T> = {}
  for (const [backend, value] of Object.entries(byBackend ?? {})) if (value !== undefined) kept[backend] = value
  if (byBackend === undefined && one !== null) kept[profileBackend(profile)] = one
  return kept
}

/**
 * A draft as the host takes it: every backend's choices, which replace what
 * the profile holds, and its own backend's as the one model and effort a
 * host before 4.10 reads. A draft with none of Pi's options sends them empty,
 * which clears what the profile holds: none at all would keep it.
 */
export function profileDraftToHost(draft: ProfileDraft): P.ProfileDraft {
  const own = profileChoices(draft, profileBackend(draft))
  const { models, efforts, ...rest } = draft
  return { ...rest, model: own.model, effort: own.effort, models, efforts, pi: draft.pi ?? { ...NO_PI_OPTIONS } }
}

/** A whole profile as the host takes it back. */
export function profileToHost({ id, createdAt, updatedAt, ...draft }: Profile): P.Profile {
  const { models, efforts } = draft
  return { ...profileDraftToHost(draft), id, models, efforts, createdAt, updatedAt }
}

export function launchedProfileFromHost(launched: P.LaunchedProfile): LaunchedProfile {
  return {
    session: sessionFromHost(launched.session),
    profile: profileFromHost(launched.profile),
    overlays: launched.overlays,
    composedInstructions: launched.composedInstructions,
    warnings: launched.warnings
  }
}

export function activityFromHost(states: readonly P.SessionActivityState[]): SessionActivityState[] {
  return states.map((state) => ({
    id: state.id,
    activity: state.activity,
    waitingFor: state.waitingFor,
    message: state.message,
    ...(state.progress === undefined ? {} : { progress: state.progress }),
    ...(state.doing === undefined ? {} : { doing: state.doing }),
    ...(state.prompt === undefined ? {} : { prompt: state.prompt }),
    claudeSessionId: state.conversationId
  }))
}

function liveFromHost(session: P.LiveSession): LiveSession {
  return {
    hostSessionId: session.hostSessionId,
    backend: session.backend,
    pid: session.pid,
    registered: session.registered,
    cwd: session.cwd,
    name: session.name,
    activity: session.activity,
    waitingFor: session.waitingFor,
    message: session.message,
    statusSinceMs: session.statusSinceMs,
    version: session.version,
    entrypoint: session.entrypoint,
    startedAtMs: session.startedAtMs,
    claudeSessionId: session.conversationId,
    // A host before protocol 4.9 says nothing of background sessions.
    background:
      session.background == null
        ? null
        : { backend: session.backend, jobId: session.background.jobId, attached: session.background.attached },
    // A host before protocol 4.13 keys each session by its pid, each its own.
    key: session.key ?? String(session.pid),
    sharedProcess: session.sharedProcess === true,
    detailsPending: session.detailsPending === true
  }
}

export function overviewFromHost(overview: P.SessionsOverview): SessionsOverview {
  return { sessions: overview.sessions.map(liveFromHost), readAtMs: overview.readAtMs }
}

/**
 * What each hosted session is holding, field by field. Every nullable field
 * is carried as it came: the host's "could not look" (null) and "nothing
 * there" ([]) stay apart all the way to the pane.
 */
export function resourcesFromHost(sets: readonly P.SessionResources[]): SessionResources[] {
  return sets.map((set) => ({
    id: set.id,
    rootPid: set.rootPid,
    processes:
      set.processes === null
        ? null
        : set.processes.map((process) => ({
            pid: process.pid,
            parentPid: process.parentPid,
            name: process.name,
            commandLine: process.commandLine,
            depth: process.depth,
            ports: process.ports === null ? null : [...process.ports]
          })),
    rootSeen: set.rootSeen,
    ports:
      set.ports === null
        ? null
        : set.ports.map((port) => ({
            port: port.port,
            pid: port.pid,
            process: port.process,
            addresses: [...port.addresses]
          })),
    opaque: set.opaque,
    atMs: set.atMs
  }))
}

/**
 * A config write's answer: a write with no conflict or no other refusal has
 * neither at all, as the desktop's own writer answers.
 */
export function writeConfigResultFromHost(result: P.WriteConfigResult): WriteConfigResult {
  return {
    ok: result.ok,
    file: result.file,
    snapshotId: result.snapshotId,
    unchanged: result.unchanged,
    ...(result.conflict === null ? {} : { conflict: result.conflict }),
    ...(result.error === null ? {} : { error: result.error })
  }
}

/** The window's request for an effective view, with every field it left out said. */
export function effectiveRequestForHost(request: EffectiveViewRequest): P.EffectiveViewRequest {
  return {
    profileId: request.profileId ?? null,
    cwd: request.cwd ?? null,
    overlays: request.overlays ?? [],
    // Only when named: a host before protocol 4.12 has no such field.
    ...(request.backend ? { backend: request.backend } : {})
  }
}

/**
 * The host's offer, with the pane layout this window last saved: the layout is
 * per device (it stays in the desktop's database), and it names each session by the
 * host's row id, which is the id the window's panels carry.
 */
export function offerFromHost(offer: P.RestoreOffer, layout: SavedPaneLayout | null): RestoreOffer {
  const sessions: RestorableSession[] = offer.sessions.map((session) => ({
    id: session.id,
    name: session.name,
    cwd: session.cwd,
    branch: session.branch,
    profile: session.profile,
    profileGone: session.profileGone,
    lastAt: session.lastAt,
    blocked: session.blocked,
    // A host before protocol 2.3 names neither.
    ...(session.agent == null ? {} : { agent: session.agent }),
    ...(session.agentProblem == null ? {} : { agentProblem: session.agentProblem }),
    // A host before protocol 3.0 names neither.
    ...(session.conversationId == null ? {} : { conversationId: session.conversationId }),
    ...(session.title == null ? {} : { title: session.title }),
    ...(session.titleUnreadable === true ? { titleUnreadable: true } : {}),
    ...(session.profileProblem == null ? {} : { profileProblem: session.profileProblem })
  }))
  return {
    sessions,
    elsewhere: offer.elsewhere,
    // A host before protocol 3.0 does not say when they were lost.
    ...(offer.lostAt == null ? {} : { lostAt: offer.lostAt }),
    layout
  }
}

export { HOST_SETTING_KEYS, HOST_WORKSPACE_KEYS, type HostSettingKey, type HostWorkspaceKey }

/**
 * The device's settings with the host's laid over (`HOST_WORKSPACE_KEYS`), or
 * the device's own while there are none. The programs the host's sessions run
 * are the window's `backendPaths`: the executable chosen for each agent, with
 * an agent left out found by the host.
 */
export function settingsWithHost(own: AppSettings, host: P.HostSettings | null): AppSettings {
  if (host === null) return own
  return {
    ...own,
    scanRoots: host.scanRoots,
    pinnedProjects: host.pinnedProjects,
    firstRunCompletedAt: host.firstRunCompletedAt,
    updateCheck: host.updateCheck,
    backendPaths: backendPathsFromHost(host.backendPaths),
    terminalShell: host.terminalShell,
    transcriptArchiveMaxBytes: host.transcriptArchiveMaxBytes,
    browserMcp: host.browserMcp,
    sessionMcp: host.sessionMcp,
    desktopMcp: host.desktopMcp,
    artifacts: host.artifacts,
    sessionAgents: host.sessionAgents,
    agentChildrenPerParent: host.agentChildrenPerParent,
    agentSessionsPerHost: host.agentSessionsPerHost,
    agentDepth: host.agentDepth,
    agentStartsPerParent: host.agentStartsPerParent,
    agentCommandsPerParent: host.agentCommandsPerParent,
    defaultBackend: host.defaultBackend,
    reachAnywhere: host.reachAnywhere,
    // One older than protocol 4.27 has no such setting.
    sharePages: host.sharePages ?? false,
    // Nor one older than 4.45 of these.
    speech: host.speech ?? false,
    // Nor one older than 4.46 of this.
    speechCleanup: host.speechCleanup ?? false,
    speechWords: host.speechWords ?? [],
    // Nor one older than 4.48 of these.
    localModelFolders: host.localModelFolders ?? [],
    localModelCard: host.localModelCard ?? 'automatic',
    localModelMemoryLimit: host.localModelMemoryLimit ?? null,
    localModelProgramFolder: host.localModelProgramFolder ?? null,
    // Nor one older than 4.49 of this.
    localModelProgram: host.localModelProgram ?? null,
    // Nor one older than 4.50 of these.
    localModelServers: host.localModelServers ?? [],
    localModelPreset: host.localModelPreset ?? null,
    reachSshPort: host.reachSshPort,
    reachRelay: host.reachRelay,
    pushRelay: host.pushRelay,
    notifyDefault: host.notifyDefault,
    notifyFromComputer: host.notifyFromComputer
  }
}

/** The host's chosen executables, each backend that has one. */
export function backendPathsFromHost(paths: P.HostSettings['backendPaths']): Record<string, string> {
  const chosen: Record<string, string> = {}
  for (const [backend, path] of Object.entries(paths)) if (path !== undefined) chosen[backend] = path
  return chosen
}

/**
 * `paths` with `backend`'s executable set to `path`, or taken out so the
 * host finds its own: `backendPaths` replaces the whole map, so every other
 * backend's is kept as `paths` holds it.
 */
export function backendPathsWith(
  paths: Readonly<Record<string, string>>,
  backend: string,
  path: string | null
): Record<string, string> {
  const others = Object.fromEntries(Object.entries(paths).filter(([id]) => id !== backend))
  return path === null ? others : { ...others, [backend]: path }
}

/**
 * Why a change of an agent's program was refused: without the host's
 * settings, the map it replaces would lose every other agent's program.
 */
export const programsNeedHostSettings = (why: string): string =>
  `The program was not changed, because the host’s settings could not be read (${why}).`

/**
 * A window's write with its program changes laid over `held`, the host's
 * programs as read for this write: each agent the write names gets its path
 * or, for `null`, is taken out; every other agent keeps what `held` has.
 */
export function settingsPatchOver(
  patch: SettingsPatch,
  held: P.HostSettings['backendPaths']
): Partial<AppSettings> {
  const { backendPaths: changes, ...rest } = patch
  if (changes === undefined) return rest
  let paths = backendPathsFromHost(held)
  for (const [backend, path] of Object.entries(changes)) paths = backendPathsWith(paths, backend, path)
  return { ...rest, backendPaths: paths }
}

/**
 * A settings patch, split into what the host keeps and what the device
 * keeps. `backendPaths` goes whole, as `settingsPatchOver` laid the window's
 * changes over the host's map.
 */
export function splitSettingsPatch(patch: Partial<AppSettings>): {
  host: P.HostSettingsPatch
  own: Partial<AppSettings>
} {
  const kept: P.HostSettingsPatch = {}
  const own: Partial<AppSettings> = { ...patch }
  if (patch.scanRoots !== undefined) kept.scanRoots = patch.scanRoots
  if (patch.pinnedProjects !== undefined) kept.pinnedProjects = patch.pinnedProjects
  if (patch.firstRunCompletedAt !== undefined) kept.firstRunCompletedAt = patch.firstRunCompletedAt
  if (patch.updateCheck !== undefined) kept.updateCheck = patch.updateCheck
  if (patch.backendPaths !== undefined) kept.backendPaths = { ...patch.backendPaths }
  if (patch.terminalShell !== undefined) kept.terminalShell = patch.terminalShell
  if (patch.transcriptArchiveMaxBytes !== undefined) kept.transcriptArchiveMaxBytes = patch.transcriptArchiveMaxBytes
  if (patch.browserMcp !== undefined) kept.browserMcp = patch.browserMcp
  if (patch.sessionMcp !== undefined) kept.sessionMcp = patch.sessionMcp
  if (patch.desktopMcp !== undefined) kept.desktopMcp = patch.desktopMcp
  if (patch.artifacts !== undefined) kept.artifacts = patch.artifacts
  if (patch.sessionAgents !== undefined) kept.sessionAgents = patch.sessionAgents
  if (patch.agentChildrenPerParent !== undefined) kept.agentChildrenPerParent = patch.agentChildrenPerParent
  if (patch.agentSessionsPerHost !== undefined) kept.agentSessionsPerHost = patch.agentSessionsPerHost
  if (patch.agentDepth !== undefined) kept.agentDepth = patch.agentDepth
  if (patch.agentStartsPerParent !== undefined) kept.agentStartsPerParent = patch.agentStartsPerParent
  if (patch.agentCommandsPerParent !== undefined) kept.agentCommandsPerParent = patch.agentCommandsPerParent
  if (patch.defaultBackend !== undefined) kept.defaultBackend = patch.defaultBackend
  if (patch.reachAnywhere !== undefined) kept.reachAnywhere = patch.reachAnywhere
  if (patch.sharePages !== undefined) kept.sharePages = patch.sharePages
  if (patch.speech !== undefined) kept.speech = patch.speech
  if (patch.speechCleanup !== undefined) kept.speechCleanup = patch.speechCleanup
  if (patch.speechWords !== undefined) kept.speechWords = patch.speechWords
  if (patch.localModelFolders !== undefined) kept.localModelFolders = patch.localModelFolders
  if (patch.localModelCard !== undefined) kept.localModelCard = patch.localModelCard
  if (patch.localModelMemoryLimit !== undefined) kept.localModelMemoryLimit = patch.localModelMemoryLimit
  if (patch.localModelProgramFolder !== undefined) kept.localModelProgramFolder = patch.localModelProgramFolder
  if (patch.localModelProgram !== undefined) kept.localModelProgram = patch.localModelProgram
  if (patch.localModelServers !== undefined) kept.localModelServers = patch.localModelServers
  if (patch.localModelPreset !== undefined) kept.localModelPreset = patch.localModelPreset
  if (patch.reachSshPort !== undefined) kept.reachSshPort = patch.reachSshPort
  if (patch.reachRelay !== undefined) kept.reachRelay = patch.reachRelay
  if (patch.pushRelay !== undefined) kept.pushRelay = patch.pushRelay
  if (patch.notifyDefault !== undefined) kept.notifyDefault = patch.notifyDefault
  if (patch.notifyFromComputer !== undefined) kept.notifyFromComputer = patch.notifyFromComputer
  for (const key of HOST_WORKSPACE_KEYS) delete own[key]
  return { host: kept, own }
}

/** A repository's state: one git answered has no `error` at all, as the desktop's own discovery says. */
export function gitStateFromHost(state: P.GitState | null | undefined): GitState | null {
  if (state === null || state === undefined) return null
  const { error, ...rest } = state
  return error === null ? rest : { ...rest, error }
}

/** Git state by project path. */
export function gitStatesFromHost(states: Partial<Record<string, P.GitState | null>>): Record<string, GitState | null> {
  const out: Record<string, GitState | null> = {}
  for (const [path, state] of Object.entries(states)) out[path] = gitStateFromHost(state)
  return out
}

export function discoveryFromHost(result: P.DiscoveryResult): DiscoveryResult {
  return { ...result, projects: result.projects.map((project) => ({ ...project, git: gitStateFromHost(project.git) })) }
}

export function cachedProjectsFromHost(rows: readonly P.CachedProject[]): CachedProject[] {
  return rows.map((row) => ({ ...row, git: gitStateFromHost(row.git) }))
}

/** A folder's git letters, by root-relative path; every path the host names has one. */
export function filesStatusFromHost(status: P.FilesStatus): FilesStatus {
  if (status.files === null) return { ...status, files: null }
  const files: Record<string, P.GitFileState> = {}
  for (const [path, state] of Object.entries(status.files)) if (state !== undefined) files[path] = state
  return { ...status, files }
}

/** A scan's state: a scan that did not fail has no `error` at all, as the desktop's own scan says. */
export function scanStatusFromHost(status: P.ScanStatus): ScanStatus {
  return status.error === null ? { running: status.running } : { running: status.running, error: status.error }
}

const AUTH: Record<'true' | 'false', AgentAuth> = { true: 'authenticated', false: 'unauthenticated' }

/**
 * What the host found of one agent backend, in the setup surfaces' words,
 * under the name the host gives it. Nothing here reads a credential: `auth`
 * is the host's answer from a sign-in artefact existing, and Unknown stays
 * Unknown.
 */
export function agentSetupFromHost(id: string, name: string, status: P.BackendStatus): AgentSetup {
  return {
    id,
    name,
    installed: status.installed,
    path: status.path,
    source: status.source,
    version: status.version,
    semver: status.semver,
    tested: status.tested,
    testedRange: status.testedRange,
    configDir: status.configDir,
    configDirExists: status.configDirExists,
    auth: status.signedIn.state === 'known' ? AUTH[status.signedIn.value ? 'true' : 'false'] : 'unknown',
    authSignal: status.signInSignal,
    error: status.error
  }
}

/**
 * Every agent a host's setup answered for, in the order its welcome lists its
 * backends (Claude Code first, the default) and under the names it gives
 * them; one the welcome does not name comes after, by its id. A backend with
 * nothing to find, such as the shell, is not in the answer and is not listed.
 * The answer is that host's own: a host on another computer lists its agents.
 */
export function agentSetupsFromHost(status: P.SetupStatus, backends: readonly P.BackendDescriptor[]): AgentSetup[] {
  const answered = new Map<string, P.BackendStatus>()
  for (const [id, each] of Object.entries(status.backends)) if (each !== undefined) answered.set(id, each)
  const agents: AgentSetup[] = []
  for (const backend of backends) {
    const each = answered.get(backend.id)
    if (each === undefined) continue
    agents.push(agentSetupFromHost(backend.id, backend.name, each))
    answered.delete(backend.id)
  }
  for (const [id, each] of answered) agents.push(agentSetupFromHost(id, id, each))
  return agents
}
