import { SESSION_STATE_LABEL } from '../../lib/sessionstate'
import type { PanelState, PanelSubject } from './types'

/** A state in words, as "needs you". */
export function stateWord(state: PanelState): string {
  if (state === null) return 'unknown'
  return state === 'lost' ? 'lost' : SESSION_STATE_LABEL[state]
}

/** The states whose word is drawn and not only their mark: something is wrong, or it is the user's turn. */
const SPOKEN: ReadonlySet<PanelState> = new Set<PanelState>(['waiting', 'error', 'failed', 'lost'])

/** The word drawn beside a state's mark, or null where the mark alone is enough. */
export function spokenState(state: PanelState): string | null {
  if (!SPOKEN.has(state)) return null
  const word = stateWord(state)
  return word.charAt(0).toUpperCase() + word.slice(1)
}

/** A panel's accessible name: what it shows, what tells it apart, its state where it has one, and that it is public. */
export const panelName = ({ name, apart, state, isPublic }: Pick<PanelSubject, 'name' | 'apart' | 'state' | 'isPublic'>): string =>
  [name, apart, state === undefined ? undefined : stateWord(state), isPublic === true ? 'public' : undefined].filter((part) => part !== undefined).join(', ')

/** What stands under a name: each thing once, and nothing the name says already. */
export function saidOnce(name: string, parts: readonly string[]): string[] {
  const said = new Set(['', name.trim().toLowerCase()])
  return parts.filter((part) => {
    const word = part.trim().toLowerCase()
    if (said.has(word)) return false
    said.add(word)
    return true
  })
}
