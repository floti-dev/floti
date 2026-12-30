import { useEffect, useLayoutEffect, useMemo, useRef, useSyncExternalStore } from 'react'
import type { Store } from '@floti/core/chat'
import type { TalkActs, TalkView } from '@floti/ui'
import { chosen, talking } from '.'
import { hostSpeech } from '../bridge'
import type { TalkPlace } from './talking'

const useStore = <T>(store: Store<T>): T => useSyncExternalStore(store.subscribe, store.get)

/** Keeps the chosen microphone for whatever listens, and says whether this computer runs speech to text. */
export function useSpeechSetup(microphone: string | null): boolean {
  const state = useStore(hostSpeech.state)
  useEffect(() => {
    chosen.microphone = microphone
  }, [microphone])
  return state !== null && state.speech.standing.kind !== 'unavailable'
}

/**
 * Talking into one place, by a key of its own, while it is drawn and `can` be
 * written to. Undefined where this computer cannot listen, or the place takes
 * no words.
 */
export function useTalk(key: string, place: TalkPlace, can: boolean): TalkView | undefined {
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
      say: (words) => latest.current.say(words),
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
      onAway: talking.away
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
