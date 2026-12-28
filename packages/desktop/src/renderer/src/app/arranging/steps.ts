import type { PaneEdge } from '@floti/core/types'

/**
 * One step of `desktop_arrange`, as the agent wrote it. The host has made the
 * path of a file whole, and says in `root` the folder it is read as part of.
 */
export interface Step {
  do: Do
  /** What later steps call the group or panel this one makes. */
  ref?: string
  group?: string
  session?: number
  name?: string
  sessions?: number[]
  groups?: string[]
  panel?: string | undefined
  beside?: string
  side?: PaneEdge
  /** The panel it is to be a tab in. */
  into?: string
  /** Only that tab, of a panel that has others. */
  alone?: boolean
  file?: string
  root?: string
  address?: string
  artifact?: string
  /** The folder a new terminal starts in, whole. */
  terminal?: string
  /** A plugin by its id, or one of its pages as `id/page`. */
  plugin?: string
  width?: number
  height?: number
}

/** What each step needs, and what it takes beside that. */
const STEPS = {
  group_make: { needs: ['name'], takes: ['sessions', 'ref'] },
  group_rename: { needs: ['group', 'name'], takes: [] },
  group_remove: { needs: ['group'], takes: [] },
  group_order: { needs: ['groups'], takes: [] },
  group_add: { needs: ['group', 'sessions'], takes: [] },
  group_take_out: { needs: ['group', 'sessions'], takes: [] },
  open: { needs: [], takes: ['file', 'root', 'address', 'artifact', 'terminal', 'plugin', 'panel', 'beside', 'side', 'into', 'ref', 'group', 'session'] },
  move: { needs: ['panel'], takes: ['side', 'beside', 'into', 'alone', 'group', 'session'] },
  size: { needs: ['panel'], takes: ['width', 'height', 'group', 'session'] },
  zoom: { needs: ['panel'], takes: ['group', 'session'] },
  minimize: { needs: ['panel'], takes: ['group', 'session'] },
  restore: { needs: ['panel'], takes: ['group', 'session'] },
  unzoom: { needs: [], takes: ['group', 'session'] },
  float: { needs: ['panel'], takes: ['alone', 'group', 'session'] },
  dock: { needs: ['panel'], takes: ['group', 'session'] },
  keep: { needs: ['panel'], takes: ['group', 'session'] },
  back: { needs: ['panel'], takes: ['group', 'session'] },
  forward: { needs: ['panel'], takes: ['group', 'session'] },
  close: { needs: ['panel'], takes: ['group', 'session'] },
  show: { needs: [], takes: ['panel', 'group', 'session'] }
} as const satisfies Record<string, { needs: ReadonlyArray<keyof Step>; takes: ReadonlyArray<keyof Step> }>

export type Do = keyof typeof STEPS

export const STEP_NAMES = Object.keys(STEPS) as Do[]
/** The most steps one call takes. */
export const STEPS_MAX = 30
/** The most characters in a group's name, as its host has it. */
const NAME_MAX = 60

const isText = (value: unknown): value is string => typeof value === 'string' && value.trim() !== ''
const isNumber = (value: unknown): value is number => Number.isSafeInteger(value) && (value as number) > 0
const isShare = (value: unknown): boolean => typeof value === 'number' && value > 0 && value < 1
const isListOf = (value: unknown, is: (each: unknown) => boolean): boolean => Array.isArray(value) && value.length > 0 && value.every(is)

const TEXT = { is: isText, words: 'some text' }
const SHARE = { is: isShare, words: 'a share of the room between 0 and 1' }
const FIELDS: Record<Exclude<keyof Step, 'do'>, { is: (value: unknown) => boolean; words: string }> = {
  ref: TEXT,
  group: { is: isText, words: 'a group’s id, or the ref of one made here' },
  session: { is: isNumber, words: 'a session’s number' },
  name: { is: (value) => isText(value) && [...value.trim()].length <= NAME_MAX, words: `a name of at most ${String(NAME_MAX)} characters` },
  sessions: { is: (value) => isListOf(value, isNumber), words: 'a list of sessions’ numbers' },
  groups: { is: (value) => isListOf(value, isText), words: 'a list of groups’ ids' },
  panel: { is: isText, words: 'a panel’s id, or the ref of one opened here' },
  beside: { is: isText, words: 'a panel’s id, or the ref of one opened here' },
  side: { is: (value) => ['left', 'right', 'top', 'bottom'].includes(value as string), words: 'left, right, top or bottom' },
  into: { is: isText, words: 'a panel’s id, or the ref of one opened here' },
  alone: { is: (value) => typeof value === 'boolean', words: 'true or false' },
  file: TEXT,
  root: TEXT,
  address: TEXT,
  artifact: TEXT,
  terminal: TEXT,
  plugin: TEXT,
  width: SHARE,
  height: SHARE
}

function problemOf(raw: unknown): string | null {
  if (typeof raw !== 'object' || raw === null) return 'it is not a step'
  const step = raw as Record<string, unknown>
  const name = step['do']
  if (typeof name !== 'string' || !Object.hasOwn(STEPS, name)) return `do is one of ${STEP_NAMES.join(', ')}`
  const { needs, takes }: { needs: readonly string[]; takes: readonly string[] } = STEPS[name as Do]
  const missing = needs.find((field) => step[field] === undefined)
  if (missing !== undefined) return `it needs ${missing}`
  for (const [field, value] of Object.entries(step)) {
    if (field === 'do' || value === undefined) continue
    if (!needs.includes(field) && !takes.includes(field)) return `it does not take ${field}`
    const { is, words } = FIELDS[field as keyof typeof FIELDS]
    if (!is(value)) return `${field} is ${words}`
  }
  if (step['group'] !== undefined && step['session'] !== undefined) return 'it takes a group or a session, not both'
  if (name === 'open') {
    const opens = ['file', 'address', 'artifact', 'terminal', 'plugin', 'panel'].filter((field) => step[field] !== undefined)
    if (opens.length !== 1) return 'it opens one thing: a file, an address, an artifact, a terminal, a plugin’s page or a session’s panel'
    if (step['file'] !== undefined && step['root'] === undefined) return 'Floti could not read which file it is'
    if (step['beside'] !== undefined && step['side'] === undefined) return 'it needs the side of the panel it is beside'
  }
  if (step['into'] !== undefined && step['side'] !== undefined) return 'it takes a side or into, not both'
  if (name === 'move' && step['into'] === undefined && step['side'] === undefined) return 'it needs a side, or into'
  if (name === 'size' && step['width'] === undefined && step['height'] === undefined) return 'it needs a width or a height'
  if (name === 'show' && ['panel', 'group', 'session'].every((field) => step[field] === undefined)) return 'it needs a session, a group or a panel'
  return null
}

/** The steps of a call, or the sentence saying which is no step and why. */
export function stepsOf(value: unknown): Step[] | string {
  const steps = typeof value === 'object' && value !== null ? (value as Record<string, unknown>)['steps'] : undefined
  if (!Array.isArray(steps) || steps.length === 0 || steps.length > STEPS_MAX) {
    return `steps is a list of 1 to ${String(STEPS_MAX)} steps.`
  }
  for (const [at, step] of steps.entries()) {
    const problem = problemOf(step)
    if (problem !== null) return `Step ${String(at + 1)}${nameOf(step)}: ${problem}.`
  }
  return (steps as Step[]).map((step) => (step.name === undefined ? step : { ...step, name: step.name.trim() }))
}

const nameOf = (step: unknown): string => {
  const name = typeof step === 'object' && step !== null ? (step as Record<string, unknown>)['do'] : undefined
  return typeof name === 'string' ? ` (${name})` : ''
}
