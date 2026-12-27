import {
  backendName,
  CLAUDE_CODE_BACKEND,
  profileChoices,
  type EffortLevel,
  type PermissionMode,
  type Profile,
  type Project
} from '@floti/core/types'
import { AUTO_CHOICE, MODE_CHOICES } from './launchAgent'

/**
 * What the new-session launcher decides before anything is drawn: which
 * folders a query lists and in what order, which profile a folder starts with,
 * and the sentence that says what Enter will run.
 *
 * Paths are compared by case folding and nothing else - the rule the sidebar's
 * pinned list and the launch warning follow, so the launcher cannot disagree
 * with either about whether two spellings are one folder.
 */

const key = (path: string): string => path.toLowerCase()

/** A folder the query listed, and where in its name the query was found. */
export interface ProjectMatch {
  project: Project
  /** `[start, end)` of the match in the name, or null where it matched the path or nothing was typed. */
  hit: readonly [number, number] | null
}

/**
 * The folders a query lists, best first.
 *
 * A name that starts with the query beats a name that contains it, which beats
 * a path that contains it, and within each the folder worked in most recently
 * comes first - with nothing typed, that recency is the whole order, since the
 * folder somebody wants is usually one they were just in. `recency` is keyed by
 * the lower-cased path; a folder with no history sorts after every folder with
 * some, by name.
 */
export function rankProjects(
  projects: readonly Project[],
  query: string,
  recency: ReadonlyMap<string, number>
): ProjectMatch[] {
  const q = query.trim().toLowerCase()
  // A path typed with either separator finds a path written with the other.
  const qPath = q.replace(/\//g, '\\')
  const ranked: { match: ProjectMatch; tier: number; at: number }[] = []

  for (const project of projects) {
    const at = recency.get(key(project.path)) ?? -1
    if (q === '') {
      ranked.push({ match: { project, hit: null }, tier: 0, at })
      continue
    }
    const name = project.name.toLowerCase()
    const index = name.indexOf(q)
    if (index === 0) ranked.push({ match: { project, hit: [0, q.length] }, tier: 0, at })
    else if (index > 0) ranked.push({ match: { project, hit: [index, index + q.length] }, tier: 1, at })
    else if (key(project.path).replace(/\//g, '\\').includes(qPath)) {
      ranked.push({ match: { project, hit: null }, tier: 2, at })
    }
  }

  return ranked
    .sort(
      (a, b) =>
        a.tier - b.tier ||
        b.at - a.at ||
        a.match.project.name.localeCompare(b.match.project.name, undefined, { sensitivity: 'base' })
    )
    .map((entry) => entry.match)
}

/**
 * The profile a folder starts with in the launcher: the one most about it, or
 * none.
 *
 * A profile is about a folder when the folder is its root or one of its
 * overlays. Profiles are mostly made at a workspace root and name their project
 * through their overlays - the workspace itself, then the repository - so the
 * root alone would match the workspace to every profile and a repository to
 * almost none. Among those that are about it, the one composing the fewest
 * folders is the most specific: the workspace's own profile for the workspace, a
 * repository's own for the repository, and a profile spanning five
 * repositories for none of them in particular.
 *
 * Ties go to the profile rooted there, then to the pinned order, then to the
 * name, so the same folder always starts with the same profile.
 */
export function profileFor(path: string, profiles: readonly Profile[]): Profile | null {
  const target = key(path)
  const candidates = profiles.flatMap((profile) => {
    const rooted = key(profile.root) === target
    if (!rooted && !profile.overlays.some((overlay) => key(overlay) === target)) return []
    const folders = new Set([key(profile.root), ...profile.overlays.map(key)])
    return [{ profile, rooted, folders: folders.size }]
  })
  candidates.sort(
    (a, b) =>
      a.folders - b.folders ||
      Number(b.rooted) - Number(a.rooted) ||
      (a.profile.pinnedOrder ?? Number.MAX_SAFE_INTEGER) -
        (b.profile.pinnedOrder ?? Number.MAX_SAFE_INTEGER) ||
      a.profile.name.localeCompare(b.profile.name, undefined, { sensitivity: 'base' })
  )
  return candidates[0]?.profile ?? null
}

/**
 * Profiles in the order a picker offers them: pinned ones first in their pinned
 * order, then the rest by name. A new array; the one passed in is left alone.
 */
export function profilesInOrder(profiles: readonly Profile[]): Profile[] {
  return [...profiles].sort(
    (a, b) =>
      (a.pinnedOrder ?? Number.MAX_SAFE_INTEGER) - (b.pinnedOrder ?? Number.MAX_SAFE_INTEGER) ||
      a.name.localeCompare(b.name, undefined, { sensitivity: 'base' })
  )
}

/**
 * A path from `~` where it is under the home directory, for a row with no room
 * for the rest. Shown only - every path Floti acts on stays absolute.
 */
export function homePath(path: string, home: string | null): string {
  if (home === null || home === '') return path
  const root = home.replace(/[\\/]+$/, '')
  const lower = key(path)
  const base = key(root)
  if (lower === base) return '~'
  if (lower.startsWith(`${base}\\`) || lower.startsWith(`${base}/`)) {
    return `~${path.slice(root.length)}`
  }
  return path
}

/** The last segment of a path. */
export function folderName(path: string): string {
  return path.split(/[\\/]+/).filter((part) => part !== '').at(-1) ?? path
}

/** One run of the launch sentence; machine parts are mono. */
export interface SentencePart {
  text: string
  mono?: true
}

/** `a`, `a and b`, `a, b and c` - each name a mono part. */
function listOf(names: readonly string[]): SentencePart[] {
  return names.flatMap((name, index): SentencePart[] => {
    const parts: SentencePart[] = [{ text: name, mono: true }]
    if (index < names.length - 2) parts.push({ text: ', ' })
    else if (index === names.length - 2) parts.push({ text: ' and ' })
    return parts
  })
}

/** What the launch sentence says of the agent a session starts as. */
export interface SentenceAgent {
  name: string
  allowedTools: readonly string[]
  disallowedTools: readonly string[]
  canStart: boolean
}

/** The new worktree a session starts in, when its agent works in one. */
export interface SentenceWorktree {
  folder: string
  branch: string
  /** The branch it is cut from. */
  from: string
}

/**
 * The launch disclosure (DESIGN.md 5): what Enter will run, in words, with the
 * program, the folder and every flag Floti supplies in mono.
 *
 * Built from the same profile fields main composes argv from, and in the same
 * terms: overlays by their folder's name, which is how their skills are typed
 * at a `/` prompt, and flags exactly as the CLI takes them. A reopened
 * conversation says so first, and never mentions an opening prompt - a resume
 * drops it.
 *
 * A session started as an agent says so ("as the research-lead agent"), with
 * its tool rules named in words (Floti's hook applies them, so no flag carries
 * them), that its instructions go in after the project's with nothing typed
 * (`rules: 'flags'`, the dialog; the popover, `rules: 'named'`, leaves that to
 * Ctrl+N), and whether it can start agents of its own. A new worktree it starts in is named
 * with its branch and the branch it is cut from. `model` and `effort` are the
 * pickers' when given, and the profile's when left out.
 *
 * An agent file with a command line (`command`) runs that line as a plain
 * panel, and the sentence says only that.
 *
 * On a backend other than Claude Code the program and its argv are that
 * backend's adapter's, which the client never sees, so the sentence names the
 * backend and says the model, effort and mode in words.
 */
export function launchSentence(options: {
  cwd: string
  home: string | null
  profile: Profile | null
  permissionMode: PermissionMode | null
  /** The conversation being reopened, by the name its row shows. */
  resume: string | null
  model?: string | null
  effort?: EffortLevel | null
  agent?: SentenceAgent | null
  rules?: 'flags' | 'named'
  worktree?: SentenceWorktree | null
  /** The command line an agent file runs as a plain terminal. */
  command?: string | null
  /**
   * The backend the launch runs on, Claude Code when left out; for a resume,
   * the conversation's own, with the command its descriptor reopens a
   * conversation with.
   */
  backend?: { id: string; name: string; resumeCommand?: string | undefined } | null
}): SentencePart[] {
  const { cwd, home, profile, permissionMode, resume } = options
  const agent = options.agent ?? null
  if (options.command != null) {
    return [
      { text: 'Runs ' },
      { text: options.command, mono: true },
      { text: ' in ' },
      { text: homePath(cwd, home), mono: true },
      { text: agent === null ? ' as a plain terminal.' : ` as a plain terminal, as the ${agent.name} role.` }
    ]
  }
  const rules = options.rules ?? 'flags'
  const worktree = resume === null ? (options.worktree ?? null) : null
  // Another backend's program and argv are its adapter's, on the host: the
  // sentence names the backend and says its choices in words.
  const backend: { id: string; name: string; resumeCommand?: string | undefined } = options.backend ?? {
    id: CLAUDE_CODE_BACKEND,
    name: backendName(CLAUDE_CODE_BACKEND)
  }
  const other = backend.id !== CLAUDE_CODE_BACKEND ? backend : null
  const reopening = (): SentencePart[] =>
    backend.resumeCommand === undefined
      ? [{ text: `Resumes “${resume ?? ''}” on ${backend.name}` }]
      : [{ text: `Resumes “${resume ?? ''}” with ` }, { text: backend.resumeCommand, mono: true }]
  const parts: SentencePart[] =
    resume !== null
      ? reopening()
      : other !== null
        ? [{ text: `Runs ${other.name}` }]
        : [{ text: 'Runs ' }, { text: 'claude', mono: true }]
  if (worktree === null) {
    parts.push({ text: ' in ' }, { text: homePath(cwd, home), mono: true })
  } else {
    parts.push(
      { text: ' in a new worktree, ' },
      { text: homePath(worktree.folder, home), mono: true },
      { text: ' on branch ' },
      { text: worktree.branch, mono: true },
      { text: ' cut from ' },
      { text: worktree.from, mono: true },
      { text: ',' }
    )
  }
  if (agent !== null) parts.push({ text: ` as the ${agent.name} role` })

  if (profile !== null) {
    parts.push({ text: ` with the ${profile.name} profile` })
    const overlays = profile.overlays.map(folderName)
    if (overlays.length > 0) parts.push({ text: ', composing ' }, ...listOf(overlays))
    const composed = new Set(profile.overlays.map(key))
    const extra = profile.access.filter((path) => !composed.has(key(path))).map(folderName)
    if (extra.length > 0) parts.push({ text: ', with access to ' }, ...listOf(extra))
  }

  // What the profile gives this backend, never another backend's.
  const saved = profileChoices(profile, backend.id)
  const model = options.model === undefined ? saved.model : options.model
  const effort = options.effort === undefined ? saved.effort : options.effort
  const named = agent !== null && (agent.allowedTools.length > 0 || agent.disallowedTools.length > 0)
  if (other !== null) {
    const choices: SentencePart[] = []
    if (model) choices.push({ text: 'model ' }, { text: model, mono: true })
    if (effort) choices.push(...(choices.length > 0 ? [{ text: ', ' }] : []), { text: 'effort ' }, { text: effort, mono: true })
    const qualified = profile !== null || agent !== null
    if (choices.length > 0) parts.push({ text: qualified ? ', and ' : ' with ' }, ...choices)
    const label = permissionMode === null ? null : (MODE_LABELS.get(permissionMode) ?? permissionMode)
    if (label !== null) {
      parts.push({ text: `${qualified || choices.length > 0 ? ',' : ''} in ${label} mode` })
    }
    if (named) parts.push({ text: choices.length > 0 || label !== null ? ' and its tool rules' : ', and its tool rules' })
  } else {
    claudeFlags(parts, { profile, agent, model, effort, permissionMode, named })
  }
  parts.push({ text: '.' })

  const prompt = resume === null ? profile?.openingPrompt?.trim() : undefined
  if (prompt) parts.push({ text: ' It opens by saying ' }, { text: prompt, mono: true }, { text: '.' })
  if (agent !== null) {
    if (rules === 'flags') {
      parts.push({ text: ' Its instructions go in after the project’s.' })
    }
    if (agent.canStart) parts.push({ text: ' It can start agents of its own.' })
  }
  return parts
}

/** Every mode's name as its picker shows it. */
const MODE_LABELS: ReadonlyMap<PermissionMode, string> = new Map(
  [...MODE_CHOICES, AUTO_CHOICE].map((choice) => [choice.mode, choice.label])
)

/** Claude Code's flags for a launch, exactly as its CLI takes them, appended to `parts`. */
function claudeFlags(
  parts: SentencePart[],
  options: {
    profile: Profile | null
    agent: SentenceAgent | null
    model: string | null
    effort: EffortLevel | null
    permissionMode: PermissionMode | null
    named: boolean
  }
): void {
  const { profile, agent, model, effort, permissionMode, named } = options
  const flags = [
    ...(model ? ['--model', model] : []),
    ...(effort ? ['--effort', effort] : []),
    ...(permissionMode !== null ? ['--permission-mode', permissionMode] : []),
    ...(profile?.agent ? ['--agent', profile.agent] : [])
  ]
  if (flags.length > 0) {
    parts.push(
      { text: profile === null && agent === null ? ' with ' : ', and ' },
      { text: flags.join(' '), mono: true }
    )
    if (named) parts.push({ text: ' and its tool rules' })
  } else if (named) {
    parts.push({ text: ', and its tool rules' })
  }
}

/** The last segment of a path, written with either separator, for a project no scan can name. */
export function baseName(path: string): string {
  return path.split(/[\\/]+/).filter((part) => part !== '').at(-1) ?? path
}
