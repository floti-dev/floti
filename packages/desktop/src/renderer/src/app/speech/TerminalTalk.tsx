import type { JSX } from 'react'
import { wordsForTerminal } from '@floti/core/chat'
import { TalkMic, TalkWave } from '@floti/ui'
import type { TerminalHost } from '../../terminal'
import { useTalk } from './useTalk'

export interface TerminalTalkProps {
  /** Tells its terminal from every other place. */
  place: string
  /** Its terminal now, which comes and goes with its panel. */
  terminal: () => TerminalHost | undefined
  /** What runs in it takes what is typed. */
  isLive: boolean
}

/** Talking into a terminal, in its panel's header: nothing is drawn over what the program shows. */
export function TerminalTalk({ place, terminal, isLive }: TerminalTalkProps): JSX.Element | null {
  const talk = useTalk(
    place,
    {
      element: () => terminal()?.element ?? null,
      // As the user's own paste, by the way that goes.
      say: (words) => {
        const term = terminal()?.term
        if (term === undefined || term.options.disableStdin === true) return false
        term.paste(wordsForTerminal(words, term.modes.bracketedPasteMode))
        return true
      },
      focus: () => terminal()?.term.focus()
    },
    isLive
  )
  if (talk === undefined) return null
  return (
    <span className="flex shrink-0 items-center gap-1">
      <TalkWave talk={talk} size="sm" />
      <TalkMic talk={talk} size="sm" />
    </span>
  )
}
