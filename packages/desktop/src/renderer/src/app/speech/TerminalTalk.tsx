import { useEffect, useRef, useState, type JSX } from 'react'
import { wordsForTerminal } from '@floti/core/chat'
import { erasing, isTyped, type Shows } from '@floti/core/speech'
import { TalkMic, TalkWave, UseOther } from '@floti/ui'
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

type Term = TerminalHost['term']

/** The two texts of what was just said, as they go into the terminal, while one of them is the last thing typed there. */
interface Improved {
  readonly shows: Shows
  readonly typed: Readonly<Record<Shows, string>>
  readonly term: Term
  /** What ran there as they came. */
  readonly then: SessionNow
}

/** Whether what was typed can have been sent or answered with meanwhile, by something other than this terminal's keys. */
function isGone({ run, activity }: SessionNow, then: SessionNow): boolean {
  return run === null || run !== then.run || isNewQuestion(activity, then.activity) || (activity?.activity === 'busy' && then.activity?.activity !== 'busy')
}

/** Talking into a terminal, in its panel's header: nothing is drawn over what the program shows. */
export function TerminalTalk({ place, terminal, isLive, now }: TerminalTalkProps): JSX.Element | null {
  const [improved, setImproved] = useState<Improved | null>(null)
  const unfollow = useRef(() => undefined as void)
  useEffect(() => () => unfollow.current(), [])
  /** Types one of the two texts and offers the other until anything else is typed. */
  const type = (next: Improved): void => {
    const { term, typed, shows } = next
    unfollow.current()
    term.paste(typed[shows])
    const gone = (): void => {
      unfollow.current()
      setImproved(null)
    }
    const following = [term.onData((data) => isTyped(data) && gone()), term.onBinary(gone)]
    unfollow.current = () => following.forEach((each) => each.dispose())
    setImproved(next)
  }
  const swap = (): void => {
    if (improved === null) return
    const { term, typed, shows, then } = improved
    unfollow.current()
    setImproved(null)
    const erased = erasing(typed[shows])
    if (terminal()?.term !== term || term.options.disableStdin === true || isGone(now(), then) || erased === null) return
    term.input(erased)
    type({ ...improved, shows: shows === 'improved' ? 'original' : 'improved' })
  }
  const talk = useTalk(
    place,
    {
      element: () => terminal()?.element ?? null,
      mark: now,
      // As the user's own paste, by the way that goes.
      say: (words, mark, original) => {
        const before = mark as SessionNow
        const { run, activity } = now()
        const term = terminal()?.term
        if (term === undefined || term.options.disableStdin === true || run === null) return 'Not typed. The terminal is closed.'
        if (run !== before.run) return 'Not typed. The terminal was restarted.'
        if (isNewQuestion(activity, before.activity)) return 'Not typed. A question came up.'
        const { bracketedPasteMode } = term.modes
        const typed = { improved: wordsForTerminal(words, bracketedPasteMode), original: wordsForTerminal(original ?? '', bracketedPasteMode) }
        // Both must go out again as they went in.
        if (erasing(typed.improved) !== null && erasing(typed.original) !== null) type({ shows: 'improved', typed, term, then: now() })
        else {
          unfollow.current()
          setImproved(null)
          term.paste(typed.improved)
        }
        return null
      },
      focus: () => terminal()?.term.focus()
    },
    isLive
  )
  if (talk === undefined) return null
  return (
    <span className="flex shrink-0 items-center gap-1">
      {improved !== null && talk.doing === 'rest' && !isGone(now(), improved.then) && <UseOther shows={improved.shows} onSwap={swap} className="hidden @[300px]:inline-flex" />}
      <TalkWave talk={talk} size="sm" />
      <TalkMic talk={talk} size="sm" />
    </span>
  )
}
