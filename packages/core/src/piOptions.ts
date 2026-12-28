/**
 * Pi's own options for one launch, as a profile and a role keep them: the
 * extensions and packages it loads beside the user's, the tools turned on or
 * off, and the models it cycles through. A launch on any other program takes
 * none of them, and Pi's own settings are never changed.
 *
 * Pure by construction and re-exported through `types.ts`: both forms read and
 * write them. The host is the judge of what is saved (`PiOptions` in
 * floti-protocol).
 */

/** Pi's id among a host's agent backends. */
export const PI_BACKEND = 'pi'

export interface PiOptions {
  /** Each a path on the host, or an `npm:` or `git:` spec, as Pi's `-e` takes one. */
  extensions: string[]
  /** `+name` for a tool turned on and `-name` for one turned off; any other stays as Pi has it. */
  tools: string[]
  /** Ids or patterns, in the order Pi cycles through them. */
  models: string[]
}

export const NO_PI_OPTIONS: Readonly<PiOptions> = { extensions: [], tools: [], models: [] }

export function hasPiOptions(options: PiOptions): boolean {
  return options.extensions.length + options.tools.length + options.models.length > 0
}

/** Pi's built-in tools: the four it has on, then the ones it has off. */
export const PI_TOOLS: readonly string[] = ['read', 'bash', 'edit', 'write', 'grep', 'find', 'ls', 'powershell']

/** What the options say of a tool, or null where Pi decides. */
export type PiToolState = 'on' | 'off' | null

/** What a form says of something typed that is no tool's exact name. */
export const PI_TOOL_NAME_PROBLEM = 'Type one tool’s exact name.'

/** A tool as it is typed, a sign before it or none, turned on or off; null for what is no exact name, such as a pattern. */
export function typedPiTool(typed: string): { name: string; state: 'on' | 'off' } | null {
  const [, sign, name] = /^([+-]?)([^\s,*?+-][^\s,*?]*)$/.exec(typed.trim()) ?? []
  return name === undefined ? null : { name, state: sign === '-' ? 'off' : 'on' }
}

const nameOf = (tool: string): string => tool.replace(/^[+-]/, '')

export function piToolState(tools: readonly string[], name: string): PiToolState {
  const said = tools.findLast((tool) => nameOf(tool) === name)
  return said === undefined ? null : said.startsWith('-') ? 'off' : 'on'
}

export function withPiTool(tools: readonly string[], name: string, state: PiToolState): string[] {
  const others = tools.filter((tool) => nameOf(tool) !== name)
  return state === null ? others : [...others, `${state === 'on' ? '+' : '-'}${name}`]
}

/** The tools a form lists: Pi's own, then the others the options name. */
export function listedPiTools(tools: readonly string[]): string[] {
  return [...new Set([...PI_TOOLS, ...tools.map(nameOf)])]
}
