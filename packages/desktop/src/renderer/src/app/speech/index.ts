import { desktop, hostSpeech } from '../bridge'
import { openMicrophone } from './microphone'
import { followTalkKey } from './talkKey'
import { Talking } from './talking'

/** The microphone chosen on this device. `App` keeps it as the settings have it. */
export const chosen: { microphone: string | null } = { microphone: null }

/** The one talking of this app, in whichever of its windows. */
export const talking = new Talking({
  speech: hostSpeech,
  microphone: () => chosen.microphone,
  open: openMicrophone,
  now: () => performance.now(),
  after: (ms, then) => {
    const timer = setTimeout(then, ms)
    return () => clearTimeout(timer)
  }
})

followTalkKey(desktop, talking, hostSpeech.state)
