import type { JSX } from 'react'
import { wordsForTerminal } from '@floti/core/chat'
import { TalkMic, TalkWave } from '@floti/ui'
import type { TerminalHost } from '../../terminal'
import type { SessionNow } from '.'
import { useTalk } from './useTalk'

export interface TerminalTalkProps {
  /** Tells its terminal from every other place. */
  place: string
  /** Its terminal now, which comes and goes with its panel. */
  terminal: () => TerminalHost | undefined
  /** What runs in it takes what is typed. */
  isLive: boolean
  /** What runs in it now, and what that does, of a session. */
  now: () => SessionNow
}

/** Whether a session waits on a question that it did not wait on before, which words must not answer. */
function isNewQuestion(now: SessionNow['activity'], before: SessionNow['activity']): boolean {
  if (now?.activity !== 'waiting') return false
  return before?.activity !== 'waiting' || now.prompt?.id !== before.prompt?.id || now.waitingFor !== before.waitingFor
}

/** Talking into a terminal, in its panel's header: nothing is drawn over what the program shows. */
export function TerminalTalk({ place, terminal, isLive, now }: TerminalTalkProps): JSX.Element | null {
  const talk = useTalk(
    place,
    {
      element: () => terminal()?.element ?? null,
      mark: now,
      // As the user's own paste, by the way that goes.
      say: (words, mark) => {
        const before = mark as SessionNow
        const { run, activity } = now()
        const term = terminal()?.term
        if (term === undefined || term.options.disableStdin === true || run === null) return 'Not typed. The terminal is closed.'
        if (run !== before.run) return 'Not typed. The terminal was restarted.'
        if (isNewQuestion(activity, before.activity)) return 'Not typed. A question came up.'
        term.paste(wordsForTerminal(words, term.modes.bracketedPasteMode))
        return null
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
