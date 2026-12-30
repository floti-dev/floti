import type { Store } from '@floti/core/chat'
import type { DesktopBridge } from '../../../../shared/ipc'
import type { SpeechKeyNow } from '../../../../shared/speechKey'
import { eachWindow, panelWindowName, windowNamed } from '../panels/flotiWindows'
import type { WindowTalking } from './windowTalking'

/**
 * Ties the key that is held to talk, which main hears (`main/speechKey.ts`), to
 * the talking: tells main in which windows a press of it is Floti's, and does
 * what main says the key did.
 */
export function followTalkKey(desktop: Pick<DesktopBridge, 'on' | 'send'>, talking: WindowTalking, standing: Store<unknown>): () => void {
  const views = new Set<Window>()
  let said = ''
  const say = (): void => {
    const takesKey = [...views]
      .filter((view) => talking.isListening || (talking.isReady && talking.placeOf(view.document.activeElement) !== null))
      .map((view) => panelWindowName(view) ?? null)
    const now: SpeechKeyNow = { takesKey, isOn: talking.isOn }
    const next = JSON.stringify(now)
    if (next === said) return
    said = next
    desktop.send('speechKey:now', now)
  }
  // As it leaves one element the next does not have it yet.
  const soon = (): void => queueMicrotask(say)
  const offWindows = eachWindow((view) => {
    views.add(view)
    view.addEventListener('focusin', soon)
    view.addEventListener('focusout', soon)
    soon()
    return () => {
      views.delete(view)
      view.removeEventListener('focusin', soon)
      view.removeEventListener('focusout', soon)
      soon()
    }
  })
  const offs = [
    offWindows,
    talking.now.subscribe(say),
    talking.onPlaces(say),
    standing.subscribe(say),
    desktop.on('speechKey:did', ({ did, window }) => {
      switch (did) {
        case 'down':
          return talking.press('key', talking.placeOf(windowNamed(window)?.document.activeElement ?? null))
        case 'up':
          return talking.release('key')
        case 'other':
          return talking.otherKey()
        case 'left':
          return talking.leave()
        case 'escape':
          return talking.discard()
        case 'hidden':
          return talking.hidden(windowNamed(window))
        case 'away':
          return talking.finish()
      }
    })
  ]
  return () => {
    for (const off of offs) off()
  }
}
