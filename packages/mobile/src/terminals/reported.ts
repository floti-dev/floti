import { isReportedState, reportedWord } from '../../../core/src/layout/reported'
import type { HostTerminal, SessionState } from '../runtime/types'
import { STATES } from '../runtime/sessions'

/** What the program in a terminal says of itself. */
export interface Reported {
  readonly state: SessionState
  /** The state in words, with how far a working one is. */
  readonly says: string
  /** What it waits on, or its error's message. */
  readonly detail: string | null
}

/** Null where no program reports, and once the shell is gone. */
export function reportedIn({ report, exited }: Pick<HostTerminal, 'report' | 'exited'>): Reported | null {
  if (exited || !report || !isReportedState(report.activity)) return null
  return {
    state: STATES[report.activity],
    says: reportedWord(report.activity, report.progress),
    detail: report.waitingFor ?? report.message
  }
}
