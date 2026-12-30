import { useLayoutEffect, useMemo, useRef, useSyncExternalStore } from 'react'
import type { Store } from '@floti/core/chat'
import type { TalkActs, TalkView } from '@floti/ui'
import { given, talking, type Given } from '.'
import { hostSpeech } from '../bridge'
import type { WindowPlace } from './windowTalking'

const useStore = <T>(store: Store<T>): T => useSyncExternalStore(store.subscribe, store.get)

/** Keeps what `App` gives the talking as it is now, and says whether this computer runs Speech dictation. */
export function useSpeechSetup(now: Given): boolean {
  const state = useStore(hostSpeech.state)
  useLayoutEffect(() => {
    Object.assign(given, now)
  })
  return state !== null && state.speech.standing.kind !== 'unavailable'
}

/**
 * Talking into one place, by a key of its own, while it is drawn and `can` be
 * written to. Undefined where this computer cannot listen, or the place takes
 * no words.
 */
export function useTalk(key: string, place: WindowPlace, can: boolean): TalkView | undefined {
  const state = useStore(hostSpeech.state)
  const now = useStore(talking.now)
  const standing = state?.speech.standing.kind ?? 'unavailable'
  const isOffered = can && standing !== 'unavailable'

  const latest = useRef(place)
  useLayoutEffect(() => {
    latest.current = place
  })
  useLayoutEffect(() => {
    if (!isOffered) return undefined
    return talking.add(key, {
      element: () => latest.current.element(),
      mark: () => latest.current.mark(),
      say: (words, mark, original) => latest.current.say(words, mark, original),
      focus: () => latest.current.focus()
    })
  }, [key, isOffered])

  const acts = useMemo<TalkActs>(
    () => ({
      onPress: () => talking.press('button', key),
      onRelease: () => talking.release('button'),
      onToggle: () => talking.toggle(key),
      onDiscard: () => talking.discard(),
      onTurnOn: () => talking.turnOn(),
      onAway: talking.away,
      onCopy: talking.copy,
      onDrop: talking.drop
    }),
    [key]
  )
  if (!isOffered || state === null) return undefined
  const isHere = now.place === key
  return {
    doing: isHere ? now.doing : 'rest',
    says: isHere ? now.says : null,
    heard: talking.heard,
    download: standing === 'downloading' ? state.speech : null,
    acts
  }
}
