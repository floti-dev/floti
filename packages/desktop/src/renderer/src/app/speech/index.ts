import type { SessionActivityState } from '@floti/core/types'
import { desktop, hostSpeech } from '../bridge'
import { openMicrophone } from './microphone'
import { followTalkKey } from './talkKey'
import { WindowTalking } from './windowTalking'

/** What a session is as the words come, which can be after its panel is gone. */
export interface SessionNow {
  /** What runs in it, another each time it is started, or null once it ended. */
  run: string | null
  /** What it does, where its host knows. */
  activity: Pick<SessionActivityState, 'activity' | 'waitingFor' | 'prompt'> | undefined
}

/** What `App` gives the talking, as it is now. */
export interface Given {
  /** The one chosen on this device. */
  microphone: string | null
  /** Keeps words that went nowhere. */
  onLost: (words: string) => void
  sessionNow: (host: string, id: number) => SessionNow
}

export const given: Given = { microphone: null, onLost: () => undefined, sessionNow: () => ({ run: null, activity: undefined }) }

/** Copies what was said, for the user who asked for it. */
export const copyWords = async (words: string): Promise<boolean> => (await desktop.invoke('clipboard:write', words)).outcome !== 'refused'

/** The one talking of this app, in whichever of its windows. */
export const talking = new WindowTalking({
  speech: hostSpeech,
  open: (from, cancelled) => openMicrophone(given.microphone, from, cancelled),
  lost: (words) => given.onLost(words),
  copy: copyWords,
  now: () => performance.now(),
  after: (ms, then) => {
    const timer = setTimeout(then, ms)
    return () => clearTimeout(timer)
  }
})

followTalkKey(desktop, talking, hostSpeech.state)
