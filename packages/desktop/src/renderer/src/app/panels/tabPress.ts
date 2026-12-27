import { useEffect } from 'react'
import { hasPrimaryModifier } from '@floti/ui'
import { eachWindow } from './flotiWindows'

/**
 * Whether what somebody just pressed asks for a tab of its own, as in a
 * browser: a press with Ctrl (Cmd on a Mac) or with the middle button, or Enter
 * with Ctrl. It is taken as something opens, which may be a round trip later,
 * and once: a press inside a frame is not heard here, and must not be answered
 * by the last one that was.
 */
let isAsked = false

export function takeTabPress(): boolean {
  const asked = isAsked
  isAsked = false
  return asked
}

const MODIFIERS = new Set(['Control', 'Meta', 'Shift', 'Alt', 'AltGraph'])

/** What opens in a panel says so by this: a middle press on it is a press. */
const OPENS = '[data-opens-panel]'

const opener = (event: Event): HTMLElement | null => (event.target as Element | null)?.closest?.<HTMLElement>(OPENS) ?? null

function hear(view: Window): () => void {
  const listening = new AbortController()
  const at = { capture: true, signal: listening.signal }
  view.addEventListener(
    'pointerdown',
    (event) => {
      // Ctrl is how a link in a terminal is followed at all.
      const isTerminal = (event.target as Element | null)?.closest?.('.xterm') != null
      isAsked = !isTerminal && ((event.button === 1 && opener(event) !== null) || (event.button === 0 && hasPrimaryModifier(event)))
    },
    at
  )
  view.addEventListener(
    'keydown',
    (event) => {
      if (!MODIFIERS.has(event.key)) isAsked = event.key === 'Enter' && hasPrimaryModifier(event)
    },
    at
  )
  // It would scroll what is under it.
  view.addEventListener('mousedown', (event) => event.button === 1 && opener(event) !== null && event.preventDefault(), at)
  view.addEventListener('auxclick', (event) => event.button === 1 && opener(event)?.click(), at)
  return () => listening.abort()
}

/** Hears the presses in Floti's window and in each panel's. */
export function useTabPress(): void {
  useEffect(() => eachWindow(hear), [])
}
