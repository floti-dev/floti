import { commandState, isReportedState, reportedWord } from '@floti/core/types'

/**
 * The word for a command child's state: what its program reports (`working
 * 40%`) or `running`, then `exited <code>`, `stopped` where the host ended it, or `ended` where its code was never seen.
 * The row's note, the row's accessible label and the capsule all say this.
 */
export function commandWord(
  session: {
    status: string
    exitCode?: number | null | undefined
    stopped?: boolean | undefined
  },
  said?: string | null,
  progress?: number | null
): string {
  const state = commandState(session, said)
  if (isReportedState(state)) return reportedWord(state, progress)
  if (state === 'running') return 'running'
  if (session.stopped === true) return 'stopped'
  const code = session.exitCode ?? null
  return code === null ? 'ended' : `exited ${String(code)}`
}
