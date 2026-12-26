import { Cell } from '../runtime/store'
import type { Store } from '../runtime/types'
import { type Choice, readChoice } from '../theme/choice'
import { appearanceKept } from './storage'

/** Read as the app loads and not after, so its first frame is in what the user chose. */
function kept(): unknown {
  try {
    return appearanceKept.load()
  } catch (error) {
    console.warn('Failed reading what the app is drawn in:', error)
    return null
  }
}

const chosen = new Cell<Choice>(readChoice(kept()))

/** What the user has the app drawn in. */
export const appearance: Store<Choice> = chosen

export function chooseAppearance(change: Partial<Choice>): void {
  const next = { ...chosen.get(), ...change }
  chosen.set(next)
  try {
    appearanceKept.save(next)
  } catch (error) {
    console.warn('Failed keeping what the app is drawn in:', error)
  }
}
