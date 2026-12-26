import type { JSX } from 'react'
import { Button } from './Button'
import { TerminalIcon } from './icons'
import { NoticeBar } from './NoticeBar'
import { StateMark } from './StateMark'

export interface ShellLostBarProps {
  /** The host the shell ran in, as the window names it: "this PC’s host". */
  hostName: string
  /** Opens a new shell in the same folder, in this pane. */
  onNewShell: () => void
}

/**
 * What a plain shell's pane says once the shell went with the host it ran in.
 *
 * A shell has no conversation to resume, so the way back is a new shell in
 * the same folder; the old screen stays readable above until then. Drawn as a
 * lost session's bar is (`SessionEndedBar`), so the two read as one state.
 */
export function ShellLostBar({ hostName, onNewShell }: ShellLostBarProps): JSX.Element {
  return (
    <NoticeBar
      role="status"
      data-shell-lost
      className="bg-surface text-warn"
      mark={<StateMark state="lost" />}
      action={
        <Button size="xs" kind="quiet" icon={<TerminalIcon width={12} height={12} />} onClick={onNewShell}>
          New shell
        </Button>
      }
    >
      <span className="font-medium">{`Shell lost: ${hostName} stopped`}</span>
    </NoticeBar>
  )
}
