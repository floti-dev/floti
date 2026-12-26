import { useEffect, useState } from 'react'
import type { SessionEnding } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { isCrash } from '../../../core/src/layout/crash'
import { exitedWith } from '../runtime/sessions'
import type { HostRuntime, HostSession } from '../runtime/types'

/** What a page says of how its session ended. */
export interface Ended {
  readonly crashed: boolean
  readonly title: string
  /** How it exited, where it crashed. */
  readonly detail: string | null
}

/** How a session ended, by the list of those that `crashed` here or by its host's `ending`, which may not be known. */
export function endedAs(crashed: HostSession | null, ending: SessionEnding | null): Ended {
  if (crashed) return { crashed: true, title: 'Session crashed', detail: crashed.detail }
  if (ending && isCrash(ending)) return { crashed: true, title: 'Session crashed', detail: exitedWith(ending.exitCode) }
  const stopped = ending?.status === 'exited' && ending.stopped === true
  return { crashed: false, title: stopped ? 'Session stopped' : 'Session ended', detail: null }
}

/** How the host says a session ended, asked for once it is `wanted`. Null until it has said, and where it cannot. */
export function useEnding(host: HostRuntime, sessionId: number, wanted: boolean): SessionEnding | null {
  const [ending, setEnding] = useState<SessionEnding | null>(null)
  useEffect(() => {
    if (!wanted) return
    let left = false
    host.request('session:endings', { ids: [sessionId] }).then(
      ([said]) => {
        if (!left && said && said.status !== 'running') setEnding(said)
      },
      // The page then says no more than that it ended.
      () => {}
    )
    return () => {
      left = true
    }
  }, [host, sessionId, wanted])
  return ending
}

/** The last lines on a session's screen, which its host keeps once it has ended, asked for once they are `wanted`. */
export function useLastLines(host: HostRuntime, sessionId: number, wanted: boolean): readonly string[] {
  const [lines, setLines] = useState<readonly string[]>([])
  useEffect(() => {
    if (!wanted) return
    let left = false
    host.request('session:lastLines', { hostSessionId: sessionId }).then(
      (said) => {
        if (!left) setLines(said.lines)
      },
      // The screen there is stays, or none.
      () => {}
    )
    return () => {
      left = true
    }
  }, [host, sessionId, wanted])
  return lines
}
