import type { JSX } from 'react'
import { cn } from '../lib/cn'
import { commandTone, type SessionState } from '../lib/sessionstate'
import { CommandChildIcon } from './icons'
import { StateMark } from './StateMark'

/**
 * What a child wears where an agent session has its state mark: the mark
 * itself, or for a command, which has no conversation to be busy or waiting
 * in, a terminal glyph in a tone of its own. Chips in a parent's crumb and the peek's
 * header both draw it, so the two agree with the Sessions tree's rows.
 */
export interface ChildMarkView {
  glyph: 'dot' | 'command'
  /** The state it is toned by, or null when the window cannot say. */
  state: SessionState | null
}

export function ChildMarkIcon({ mark }: { mark: ChildMarkView }): JSX.Element {
  if (mark.glyph === 'command') {
    return (
      <span
        aria-hidden
        data-child-command={mark.state ?? 'unknown'}
        className={cn('grid size-3 shrink-0 place-items-center', commandTone(mark.state))}
      >
        <CommandChildIcon />
      </span>
    )
  }
  return (
    <span aria-hidden data-child-dot={mark.state ?? 'unknown'} className="grid shrink-0 place-items-center">
      <StateMark state={mark.state} />
    </span>
  )
}
