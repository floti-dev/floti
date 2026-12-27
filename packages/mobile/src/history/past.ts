import type { HistorySession } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { ago } from '../hosts/home'
import type { HostId } from '../runtime/types'

/** As a host from protocol 4.30 lists one: with the number of the session it was last run in, where Floti ran it. */
type Recorded = HistorySession & { readonly hostSessionId?: number }

/** A session that is over and can be resumed, as History lists it. */
export interface PastSession {
  readonly hostId: HostId
  /** Its agent's id for it, which it is resumed by. */
  readonly conversationId: string
  /** The host's number for it, or null where the host gives none: Floti did not run it, or the host is older. */
  readonly sessionId: number | null
  readonly name: string
  readonly backend: string
  readonly folder: string
  /** The agent it was started as, or null for none. */
  readonly agent: string | null
  /** When something was last said in it, epoch ms, by the phone's clock. */
  readonly at: number
  /** What was said in it that a search found, or null. */
  readonly line: string | null
}

/** `session` of a host whose clock the phone's is `ahead` of. */
export function pastOf(session: Recorded, hostId: HostId, ahead: number): PastSession {
  const { label, agentTitle, title } = session
  return {
    hostId,
    conversationId: session.sessionId,
    sessionId: session.hostSessionId ?? null,
    name: label ?? agentTitle ?? title,
    backend: session.backend,
    folder: session.project,
    agent: session.agent ?? null,
    at: session.lastAt + ahead,
    line: session.matches?.[0]?.text ?? session.match ?? null
  }
}

/** How long ago `at` was, as a row says it. */
export function agoOf(at: number, now: number): string {
  const since = ago(at, now)
  return since === 'now' ? since : `${since} ago`
}

const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December']

/** The day `at` is on: `Today`, `Yesterday`, `December 24`, and the year with it for another year's. */
export function dayOf(at: number, now: number): string {
  const [then, today] = [new Date(at), new Date(now)]
  // A clock may be a little behind the host's.
  if (at >= now || then.toDateString() === today.toDateString()) return 'Today'
  const yesterday = new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1)
  if (then.toDateString() === yesterday.toDateString()) return 'Yesterday'
  const day = `${MONTHS[then.getMonth()]} ${then.getDate()}`
  return then.getFullYear() === today.getFullYear() ? day : `${day}, ${then.getFullYear()}`
}

export interface Day {
  readonly title: string
  readonly data: readonly PastSession[]
}

/** `sessions`, the newest first, by the day each was last worked in. */
export function byDay(sessions: readonly PastSession[], now: number): readonly Day[] {
  const days: { title: string; data: PastSession[] }[] = []
  for (const session of sessions) {
    const title = dayOf(session.at, now)
    const last = days.at(-1)
    if (last?.title === title) last.data.push(session)
    else days.push({ title, data: [session] })
  }
  return days
}

/** A part of a line, and whether it is a word that was searched for. */
export interface Piece {
  readonly text: string
  readonly found: boolean
}

/** How much of a line is kept before the word it was found by: a row shows one line. */
const LEAD = 34

/** A line of a conversation on one line, from shortly before the first of the words `typed`, with each of them apart. */
export function piecesOf(line: string, typed: string): readonly Piece[] {
  const text = line.replace(/\s+/g, ' ').trim()
  const words = typed.split(/[^\p{L}\p{N}_]+/u).filter(Boolean)
  if (words.length === 0) return [{ text, found: false }]
  const any = words.sort((a, b) => b.length - a.length).join('|')
  // The host finds words by how they begin, and a part of one only in what the user typed.
  const starts = new RegExp(`(?<![\\p{L}\\p{N}_])(?:${any})`, 'giu')
  const matches = [...text.matchAll(starts)]
  const found = matches.length > 0 ? matches : [...text.matchAll(new RegExp(any, 'giu'))]
  const first = found[0]
  if (!first) return [{ text, found: false }]
  const from = startOf(text, first.index)
  const pieces: Piece[] = []
  let end = from
  if (from > 0) pieces.push({ text: '…', found: false })
  for (const { 0: word, index } of found) {
    if (index > end) pieces.push({ text: text.slice(end, index), found: false })
    pieces.push({ text: word, found: true })
    end = index + word.length
  }
  if (end < text.length) pieces.push({ text: text.slice(end), found: false })
  return pieces
}

/** Where a line that is cut before `index` begins: at a word, `LEAD` before it at most. */
function startOf(text: string, index: number): number {
  if (index <= LEAD) return 0
  const space = text.indexOf(' ', index - LEAD - 1)
  return space >= 0 && space < index ? space + 1 : index
}
