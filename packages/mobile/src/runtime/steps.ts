/** Where a connection's time went, step by step, in words that name no computer. */

import type { ChatLoad } from './channels'

/** The steps of a connection, in the order they come. `list` is the host's first list of its sessions. */
export const STEPS = ['lookup', 'tcp', 'keyExchange', 'signIn', 'floti', 'welcome', 'list'] as const
export type Step = (typeof STEPS)[number]

/** How long each step took, in ms. The last there is of a connection that failed is the step it was in. */
export type StepTimes = Readonly<Partial<Record<Step, number | undefined>>>

/** The last connection that was made, or failed. */
export interface Tried {
  readonly connected: boolean
  readonly times: StepTimes
  /** What came until the session list was there. Absent for one that failed. */
  readonly bytes?: number
}

const NAMES: Record<Step, string> = {
  lookup: 'name lookup',
  tcp: 'TCP',
  keyExchange: 'key exchange',
  signIn: 'sign-in',
  floti: 'Floti',
  welcome: 'welcome',
  list: 'session list'
}

/** What a person can tell apart: the way there, getting in, and Floti. */
const PARTS: Record<Step, string> = {
  lookup: 'network',
  tcp: 'network',
  keyExchange: 'sign-in',
  signIn: 'sign-in',
  floti: 'Floti',
  welcome: 'Floti',
  list: 'Floti'
}

/** One line for the host's details: `Connected in 1.4 s: network 0.8, sign-in 0.3, Floti 0.3`. Null where no step was begun. */
export function inShort(tried: Tried): string | null {
  return line(tried, PARTS)
}

/** One line for the log, with every step. */
export function inFull(tried: Tried): string | null {
  return line(tried, NAMES)
}

function line({ connected, times, bytes }: Tried, names: Record<Step, string>): string | null {
  const took = new Map<string, number>()
  for (const step of STEPS) {
    const ms = times[step]
    if (ms !== undefined) took.set(names[step], (took.get(names[step]) ?? 0) + ms)
  }
  const last = [...took.keys()].at(-1)
  if (last === undefined) return null
  const total = seconds([...took.values()].reduce((sum, ms) => sum + ms, 0))
  const each = [...took].map(([name, ms]) => `${name} ${seconds(ms)}`).join(', ')
  return `${connected ? `Connected in ${total} s` : `Failed at ${last} after ${total} s`}: ${each}${bytes === undefined ? '' : `, ${kilobytes(bytes)}`}`
}

/** One line for how long a chat took from the tap: `Chat in 2.2 s, 46 KB`. */
export const chatLine = ({ ms, bytes }: ChatLoad) => `Chat in ${seconds(ms)} s, ${kilobytes(bytes)}`

const kilobytes = (bytes: number) => `${Math.round(bytes / 1000)} KB`

const seconds = (ms: number) => (ms / 1000).toFixed(1)
