import type {
  BackendDescriptor,
  LaunchSessionRequest,
  PtermOpenRequest,
  PermissionMode,
  Profile
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { HostNow } from '../hosts/home'
import type { HostId } from '../runtime/types'
import { type Choices, type Folder, type Role, sameCase, type Shell } from './choices'

/**
 * What the user chose for a new session. A choice that is absent was not made:
 * it follows the folder, the role and the profile, as in the desktop's
 * launcher (`packages/ui/src/lib/launchAgent.ts`).
 */
export interface Draft {
  readonly folder?: Folder
  readonly role?: string | null
  readonly profile?: number | null
  readonly program?: string
  /** The program `model` and `effort` were chosen for. They hold on no other. */
  readonly on?: string | null
  readonly model?: string | null
  readonly effort?: string | null
  readonly mode?: PermissionMode | null
  /** The path of a plain terminal's shell. */
  readonly shell?: string
}

/** What was started last on a host. */
export interface LastStart {
  /** Epoch ms. */
  readonly at: number
  readonly draft: Draft
}

/** A session as it would start now, each choice made or filled in. */
export interface Plan {
  readonly folder: Folder | null
  readonly role: Role | null
  readonly profile: Profile | null
  /** The programs to choose from: the role's, or all there are. */
  readonly programs: readonly BackendDescriptor[]
  readonly program: BackendDescriptor | null
  readonly model: string | null
  readonly effort: string | null
  readonly efforts: readonly string[]
  readonly mode: PermissionMode | null
  readonly modes: readonly PermissionMode[]
  /** The command line a role runs in place of a program, with nothing else to choose. */
  readonly command: string | null
}

export const MODE_NAMES: Readonly<Record<PermissionMode, string>> = {
  plan: 'Plan',
  manual: 'Ask first',
  acceptEdits: 'Accept edits',
  dontAsk: 'Don’t ask',
  bypassPermissions: 'Bypass permissions',
  auto: 'Auto'
}

const MODES: readonly PermissionMode[] = ['plan', 'manual', 'acceptEdits', 'dontAsk', 'bypassPermissions']

/** The host's backend that runs a command line. */
export const PLAIN_BACKEND = 'shell'

/** Fills in what `draft` leaves open from what the host offers. */
export function planOf(draft: Draft, choices: Choices): Plan {
  const folder = draft.folder ?? choices.folders[0] ?? null
  const role = choices.roles.find(({ name, runs }) => runs !== null && name === draft.role) ?? null
  const agent = role?.runs ?? null
  const command = agent?.fields.command ?? null
  if (command !== null) {
    const none = { profile: null, program: null, model: null, effort: null, mode: null }
    return { folder, role, command, ...none, programs: [], efforts: [], modes: [] }
  }
  const profile = profileOf(draft, choices, folder, agent?.fields.profile ?? null)
  const programs = agent
    ? agent.backends.flatMap((id) => choices.programs.find((program) => same(program.id, id)) ?? [])
    : choices.programs
  const named = (id: string | null | undefined) =>
    id == null ? undefined : programs.find((program) => same(program.id, id))
  const program =
    named(draft.program) ??
    named(profile?.backend) ??
    (agent ? undefined : named(choices.startsOn)) ??
    programs[0] ??
    null
  const id = program?.id ?? null
  const chosen: Draft = draft.on === id ? draft : {}
  const saved = { model: entry(profile?.models, id) ?? null, effort: entry(profile?.efforts, id) ?? null }

  const model = chosen.model !== undefined ? chosen.model : (entry(agent?.fields.models, id) ?? saved.model)
  const efforts = effortsOf(program, model)
  const wanted = chosen.effort !== undefined ? chosen.effort : (entry(agent?.fields.efforts, id) ?? saved.effort)
  const effort = [wanted, saved.effort].find((each) => each !== null && efforts.includes(each)) ?? null

  const modes = program?.auto ? [...MODES, 'auto' as const] : MODES
  const mode = draft.mode !== undefined ? draft.mode : (agent?.fields.permission ?? profile?.permissionMode ?? null)
  return {
    folder,
    role,
    profile,
    programs,
    program,
    model,
    effort: wanted === null ? null : effort,
    efforts,
    mode: mode !== null && modes.includes(mode) ? mode : null,
    modes,
    command
  }
}

/** The levels a model takes: its own where the program names them. Any text can be a model, a name every object has among them. */
function effortsOf(program: BackendDescriptor | null, model: string | null): readonly string[] {
  const byModel = program?.modelEfforts ?? {}
  return (model !== null && Object.hasOwn(byModel, model) ? byModel[model] : undefined) ?? program?.efforts ?? []
}

function profileOf(draft: Draft, { profiles }: Choices, folder: Folder | null, role: string | null): Profile | null {
  if (draft.profile !== undefined) return profiles.find(({ id }) => id === draft.profile) ?? null
  const named = role === null ? undefined : profiles.find(({ name }) => same(name.trim(), role.trim()))
  return named ?? (folder ? profileFor(folder.path, profiles) : null)
}

/**
 * The profile most about a folder: of those that have it as their root or an
 * overlay, the one of the fewest folders. `profiles` are in their own order,
 * which settles a tie.
 */
function profileFor(path: string, profiles: readonly Profile[]): Profile | null {
  const folder = sameCase(path)
  const about = profiles.flatMap((profile) => {
    const root = sameCase(profile.root)
    const folders = new Set([root, ...profile.overlays.map(sameCase)])
    return folders.has(folder) ? [{ profile, size: folders.size, rooted: root === folder }] : []
  })
  about.sort((a, b) => a.size - b.size || Number(b.rooted) - Number(a.rooted))
  return about[0]?.profile ?? null
}

type Choosable = 'folder' | 'role' | 'profile' | 'program' | 'mode' | 'shell'

const OF_PROGRAM = ['on', 'model', 'effort', 'mode'] as const

/**
 * What each choice brings of its own, so that what was chosen of it before
 * goes. In the order of the sheet: nothing changes over what is chosen.
 */
const BRINGS: Readonly<Record<Choosable, readonly (keyof Draft)[]>> = {
  folder: ['profile'],
  role: ['profile', 'program', ...OF_PROGRAM],
  profile: ['program', ...OF_PROGRAM],
  program: OF_PROGRAM,
  mode: [],
  shell: []
}

export function choose<K extends Choosable>(draft: Draft, what: K, choice: NonNullable<Draft[K]> | null): Draft {
  const kept = Object.entries(draft).filter(([key]) => !BRINGS[what].some((each) => each === key))
  return { ...Object.fromEntries(kept), [what]: choice }
}

/** Chooses a model or an effort for the program the plan has. */
export function chooseOfProgram(draft: Draft, { program }: Plan, choice: Pick<Draft, 'model' | 'effort'>): Draft {
  const on = program?.id ?? null
  if (draft.on === on) return { ...draft, ...choice }
  const { model: _model, effort: _effort, ...rest } = draft
  return { ...rest, ...choice, on }
}

/** What the host is asked for: what the sheet shows, and nothing it does not. */
export function requestOf(plan: Plan, folder: Folder, grid: { cols: number; rows: number }): LaunchSessionRequest {
  return {
    cwd: folder.path,
    projectPath: folder.isProject ? folder.path : null,
    name: null,
    profileId: plan.profile?.id ?? null,
    permissionMode: plan.mode,
    resume: null,
    backend: plan.command === null ? (plan.program?.id ?? null) : PLAIN_BACKEND,
    ...(plan.role ? { agent: plan.role.name } : {}),
    chosen: { model: plan.model, effort: plan.effort },
    ...grid
  }
}

/** The shell a plain terminal would run: the one chosen, while the host has it, or its default. Null leaves it to the host. */
export function shellOf({ shell }: Draft, { shells, shell: usual }: Choices): Shell | null {
  const at = (path: string | null | undefined) => shells.find((each) => each.path === path)
  return at(shell) ?? at(usual) ?? null
}

/** Asks for a terminal of its own, and not for the one a computer may have open in the folder. */
export function terminalRequestOf(folder: Folder, shell: Shell | null, grid: { cols: number; rows: number }): PtermOpenRequest {
  return { path: folder.path, shell: shell?.path ?? null, separate: true, ...grid }
}

/** The terminal's grid that fills a phone's screen of this size, in dp, at the size it is easiest read. */
export function gridFor(width: number, height: number): { cols: number; rows: number } {
  const within = (least: number, count: number, most: number) => Math.max(least, Math.min(most, Math.floor(count)))
  // A cell of the terminal's page, and what stands over and under it.
  return { cols: within(40, (width - 12) / 7.4, 120), rows: within(24, (height - 190) / 15, 60) }
}

/** The host the sheet opens on: the one started on last, of those that are there to start on. */
export function hostToStartOn(
  hosts: readonly Pick<HostNow, 'host' | 'state'>[],
  last: ReadonlyMap<HostId, LastStart>
): HostId | null {
  const at = ({ host }: Pick<HostNow, 'host'>) => last.get(host.id)?.at ?? 0
  const online = hosts.filter(({ state }) => state.state === 'online')
  const [first] = [...(online.length > 0 ? online : hosts)].sort((a, b) => at(b) - at(a))
  return first?.host.id ?? null
}

const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase()

/** What `map` has for a program, whatever the case of its id. */
function entry(map: { readonly [id in string]?: string } | undefined, id: string | null): string | undefined {
  if (!map || id === null) return undefined
  return Object.entries(map).find(([key]) => same(key, id))?.[1]
}
