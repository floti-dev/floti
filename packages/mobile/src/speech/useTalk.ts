import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { AppState } from 'react-native'
import type { Store } from '../../../core/src/chat/host'
import type { Outbox } from '../../../core/src/chat/outbox'
import { type TalkHeard, Talking } from '../../../core/src/speech/talking'
import { useStore } from '../hosts'
import { askForMicrophone, mayUseMicrophone, openPhoneMicrophone } from '../native/microphone'
import type { HostRuntime } from '../runtime/types'
import type { Cursor } from '../session/chat/cursor'
import { clock } from '../session/clock'
import { Presses } from './presses'
import { PhoneSpeech } from './speech'

interface HostTalking {
  readonly speech: PhoneSpeech
  readonly talking: Talking
}

const talkings = new WeakMap<HostRuntime, HostTalking>()

/** The one talking to a host, which goes on while its page is left: the words still go in the box. */
export function talkingOf(host: HostRuntime): HostTalking {
  const known = talkings.get(host)
  if (known) return known
  const speech = new PhoneSpeech(host)
  const talking = new Talking({
    speech,
    open: openPhoneMicrophone,
    // A session's outbox takes them whatever became of its page.
    lost: () => {},
    copy: () => Promise.resolve(false),
    now: clock.now,
    after: clock.after
  })
  const made = { speech, talking }
  talkings.set(host, made)
  return made
}

/** What stands over the box: what went wrong, and what may put it right. */
export interface TalkTrouble {
  readonly text: string
  readonly helps: 'again' | 'settings' | null
}

export interface Talk {
  readonly doing: 'rest' | 'listening' | 'writing'
  readonly heard: Store<TalkHeard>
  /** How much of what is downloaded is here, from 0 to 1, or null while nothing is. */
  readonly download: number | null
  readonly trouble: TalkTrouble | null
  readonly presses: Presses
  discard(): void
  turnOn(): void
}

interface TalkInto {
  host: HostRuntime
  /** Which box it is, among those of the host. It stays the same. */
  box: string
  outbox: Outbox
  cursor: Cursor
  /** Whether the user is looking at it. */
  showing: boolean
  /** Dictation is off there, and the user pressed the microphone. */
  onOffer: () => void
}

/**
 * Talking into a message box while it is on show, or null where its host cannot
 * listen. The page going out of sight ends it, and what was said is written down.
 */
export function useTalk({ host, box, outbox, cursor, showing, onOffer }: TalkInto): Talk | null {
  const { speech, talking } = talkingOf(host)
  const state = useStore(speech.state)
  const now = useStore(talking.now)
  useEffect(speech.follow, [speech])
  const standing = state?.speech.standing.kind ?? 'unavailable'
  const isOffered = standing !== 'unavailable'

  const latest = useRef({ onOffer })
  useLayoutEffect(() => {
    latest.current = { onOffer }
  })
  useLayoutEffect(() => {
    if (!isOffered || !showing) return
    return talking.add(box, {
      mark: () => null,
      // Into this session's, whichever is on show by then.
      say: (words, _mark, original) => {
        outbox.say(words, cursor.in(outbox), original)
        return null
      },
      // The keyboard stays as it is: whoever talks may want the room.
      focus: () => {}
    })
  }, [talking, box, outbox, cursor, isOffered, showing])

  const [presses] = useState(() => {
    const connection = () => {
      const now = host.state.get()
      return now.state === 'online' ? now.welcome : null
    }
    return new Presses({ speech, talking, box, ask: askForMicrophone, connection, onOffer: () => latest.current.onOffer() })
  })
  useEffect(() => (showing ? presses.leave : undefined), [presses, showing])
  const isRefused = useStore(presses.refused)
  useEffect(() => {
    if (!isOffered) return
    const look = () => void mayUseMicrophone().then((allowed) => presses.allowed(allowed))
    look()
    // The user may come back from the settings.
    const listening = AppState.addEventListener('change', (state) => {
      if (state === 'active') look()
    })
    return () => listening.remove()
  }, [presses, isOffered])

  if (!isOffered || state === null) return null
  const isHere = now.place === box
  const says = isHere && now.says?.what === 'trouble' ? now.says : null
  const trouble: TalkTrouble | null = isRefused
    ? { text: 'Microphone access is off', helps: 'settings' }
    : says && { text: says.text, helps: says.canRetry ? 'again' : null }
  const { bytes, here } = state.speech
  return {
    doing: isHere ? now.doing : 'rest',
    heard: talking.heard,
    download: standing === 'downloading' ? (bytes === 0 ? 0 : here / bytes) : null,
    trouble,
    presses,
    discard: () => {
      presses.leave()
      talking.discard()
    },
    turnOn: () => talking.turnOn()
  }
}
