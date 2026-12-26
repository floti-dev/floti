import type { SessionActivity } from '@floti/core/types'

/**
 * What a session's state looks like, in one place. Which mark says what is in
 * DESIGN.md, "The session's state". `StateMark` is the component; the maps
 * here are what it and every other surface take the tones from.
 */

/**
 * Everything a session's dot can say.
 *
 * Eight and not three. The first three are Floti's own knowledge of the
 * process; the five after them are what the session says about itself, in its
 * backend's own records (Claude Code's live registry) or else in the OSC 7501
 * reports its program writes. `error` only ever comes from a report.
 */
export type SessionState = 'running' | 'ended' | 'failed' | SessionActivity

/** The shapes a state is drawn in, so that colour is never all that says it. */
export type StateShape = 'open' | 'ring' | 'dotted' | 'disc' | 'tick' | 'cross'

/**
 * Open where something runs, a ring at rest, a disc for you, a tick once
 * finished, a cross for gone wrong, and a dotted ring where nobody can tell.
 */
const STATE_MARK: Record<SessionState, { shape: StateShape; tone: string }> = {
  // Alive, saying nothing: drawn as `idle`, never as a mark nobody can interpret.
  running: { shape: 'ring', tone: 'text-fg-subtle' },
  ended: { shape: 'tick', tone: 'text-fg-muted' },
  failed: { shape: 'cross', tone: 'text-danger' },
  busy: { shape: 'open', tone: 'text-success' },
  // Blocked on you: the only mark that is filled.
  waiting: { shape: 'disc', tone: 'text-warn' },
  // Handed back with a background task still live: open, in the tone of rest.
  shell: { shape: 'open', tone: 'text-fg-subtle' },
  idle: { shape: 'ring', tone: 'text-fg-subtle' },
  // Alive, and its program reports an error. The label tells it from `failed`,
  // which has exited with a code.
  error: { shape: 'cross', tone: 'text-danger' }
}

/**
 * The mark of a state, of a session whose host cannot be reached (`lost`), or
 * of one the window cannot tell (null). `StateMark` draws it.
 */
export function sessionStateMark(state: SessionState | 'lost' | null): { shape: StateShape; tone: string } {
  if (state === null) return { shape: 'dotted', tone: 'text-fg-subtle' }
  if (state === 'lost') return { shape: 'ring', tone: 'text-warn' }
  return STATE_MARK[state]
}

/** The marks as far as one element's own box can draw them, for a dot that is not a `StateMark`. */
export const SESSION_STATE_DOT: Record<SessionState, string> = {
  running: 'size-2 border-[1.5px] border-fg-subtle',
  ended: 'size-2 border-[1.5px] border-off',
  failed: 'size-2 bg-danger',
  busy: 'size-2 border-[1.5px] border-success border-l-transparent',
  waiting: 'size-2 bg-warn',
  shell: 'size-2 border-[1.5px] border-fg-subtle border-l-transparent',
  idle: 'size-2 border-[1.5px] border-fg-subtle',
  error: 'size-2 bg-danger'
}

/**
 * The tone of a command child's terminal glyph, which takes the tone a dot
 * would: success while it runs, fg-subtle once it exited 0 (or its end was all
 * that was seen), danger for any other exit code. The Sessions tree's row and
 * the family view's header both draw the glyph, and both take it from here.
 */
export function commandTone(state: SessionState | null): string {
  if (state === 'failed') return 'text-danger'
  if (state === null || state === 'ended') return 'text-fg-subtle'
  return 'text-success'
}

/** The same eight, in words, for a label and for anyone not using colour. */
export const SESSION_STATE_LABEL: Record<SessionState, string> = {
  running: 'running',
  ended: 'ended',
  failed: 'exited with an error',
  busy: 'working',
  waiting: 'waiting for you',
  shell: 'finished, background task still running',
  idle: 'ready',
  error: 'reports an error'
}
