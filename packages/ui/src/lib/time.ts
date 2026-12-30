/**
 * Ages, in the width a list row has.
 *
 * A session list is read by recency, not by date: "3d" answers "is this the
 * thing I was doing on Friday" faster than "6 Aug 2026" does, and it fits
 * beside a project name. The exact timestamp is on the detail panel, where
 * there is room for it and a reason to want it.
 */

const MINUTE = 60_000
const HOUR = 60 * MINUTE
const DAY = 24 * HOUR
const WEEK = 7 * DAY
const YEAR = 365 * DAY

export function formatAge(at: number, now = Date.now()): string {
  const ms = now - at
  // Clock skew, or a machine whose time stepped back between the CLI writing
  // the record and Floti reading it. "in 3 minutes" would be nonsense; "now" is
  // at least not wrong by much.
  if (ms < MINUTE) return 'now'
  if (ms < HOUR) return `${String(Math.floor(ms / MINUTE))}m`
  if (ms < DAY) return `${String(Math.floor(ms / HOUR))}h`
  if (ms < WEEK) return `${String(Math.floor(ms / DAY))}d`
  if (ms < YEAR) return `${String(Math.floor(ms / WEEK))}w`
  return `${String(Math.floor(ms / YEAR))}y`
}

/** `formatAge` where it stands alone: "2m ago", "now". */
export function formatAgo(at: number, now = Date.now()): string {
  const age = formatAge(at, now)
  return age === 'now' ? age : `${age} ago`
}

/** The full moment, for a tooltip or a detail row. */
export function formatMoment(at: number): string {
  return new Date(at).toLocaleString(undefined, {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit'
  })
}

/** A moment as it is said in a sentence: "9:42 AM" today, "yesterday", and the date before that. */
export function formatWhen(at: number, now = Date.now()): string {
  const date = new Date(at)
  if (Number.isNaN(date.getTime())) return 'unknown'
  const today = new Date(now)
  const yesterday = new Date(now)
  yesterday.setDate(yesterday.getDate() - 1)
  if (date.toDateString() === today.toDateString()) return date.toLocaleTimeString(undefined, { timeStyle: 'short' })
  if (date.toDateString() === yesterday.toDateString()) return 'yesterday'
  const year = date.getFullYear() === today.getFullYear() ? {} : ({ year: 'numeric' } as const)
  return date.toLocaleDateString(undefined, { month: 'short', day: 'numeric', ...year })
}

/** `1.2 MB`, for a transcript whose size is the evidence it still exists. */
export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${String(bytes)} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  // GB became reachable with the transcript archive's ceiling, which defaults
  // to one. Nothing else in the app gets near it - the largest transcript on
  // the machine this was written against is 4 MB - so the tier is here for the
  // limit rather than for the things measured against it.
  if (bytes < 1024 ** 3) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
  return `${(bytes / 1024 ** 3).toFixed(bytes % 1024 ** 3 === 0 ? 0 : 1)} GB`
}
