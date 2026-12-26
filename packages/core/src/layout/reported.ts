/**
 * What a command or a plain terminal says of itself. Neither has a
 * conversation to be busy or waiting in, so all either has is what its own
 * program reports (OSC 7501). It imports nothing, as the phone reads it too.
 */

/** The states a program reports. */
export type ReportedState = 'busy' | 'waiting' | 'idle' | 'error'

/** Whether `state` is one a program reports, and not one Floti gives a session that says nothing. */
export function isReportedState(state: string | null | undefined): state is ReportedState {
  return state === 'busy' || state === 'waiting' || state === 'idle' || state === 'error'
}

/** The state in words, with how far a working program says it is: `working 40%`. */
export function reportedWord(state: ReportedState, progress?: number | null): string {
  switch (state) {
    case 'busy':
      return progress === undefined || progress === null ? 'working' : `working ${String(progress)}%`
    case 'waiting':
      return 'needs you'
    case 'idle':
      return 'idle'
    case 'error':
      return 'error'
  }
}
