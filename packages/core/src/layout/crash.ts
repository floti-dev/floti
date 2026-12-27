/**
 * Which ends of a session are a crash: its program exited by itself, and not
 * as one that is done. One that a person, its parent or Floti stopped did not
 * crash, whatever number the system gave its end. The host tells phones of a
 * crash by the same rule (`crash_code` in `crates/host/src/server/records.rs`),
 * and leaves out a child's, which its parent sees to (`users_crash` there).
 * The phone takes this file by its path, so it imports nothing.
 */

/** What the rule reads of a session, as its record or its ending has it. */
export interface CrashMember {
  status: string
  exitCode?: number | null | undefined
  /** Whether the host ended it, for a host too old to say who did. */
  stopped?: boolean | undefined
  /** Who ended it; absent on such a host. */
  endedBy?: string | undefined
}

/** Whether a session crashed. An exit code that was never seen says nothing. */
export function isCrash({ status, exitCode, stopped, endedBy }: CrashMember): boolean {
  if (status !== 'exited' || stopped === true) return false
  return (endedBy ?? 'exited') === 'exited' && (exitCode ?? 0) !== 0
}
