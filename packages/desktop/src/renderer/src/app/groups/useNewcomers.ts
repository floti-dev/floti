import { useCallback, useRef } from 'react'
import { LOCAL_HOST_KEY, paneId, sessionRef, type SessionRecord, type SessionRef } from '@floti/core/types'

export interface Newcomers {
  /** Has the window list a session its host started or resumed just now. */
  adopt: (host: string, record: SessionRecord) => void
  /** A session as the window lists it, or as it was adopted while that is not drawn yet. */
  recordOf: (session: SessionRef) => SessionRecord | undefined
}

/**
 * The sessions a host answered with a moment ago. One is adopted and shown in
 * one go, before the window is drawn with it, and which groups it is in is
 * asked right then: a session resumed from History is still in those it was in.
 */
export function useNewcomers(
  listed: (session: SessionRef) => SessionRecord | undefined,
  adopt: { here: (record: SessionRecord) => void; there: (host: string, record: SessionRecord) => void }
): Newcomers {
  const { here, there } = adopt
  const came = useRef(new Map<string, SessionRecord>())
  return {
    adopt: useCallback(
      (host, record) => {
        came.current.set(paneId(sessionRef(record.id, host)), record)
        if (host === LOCAL_HOST_KEY) here(record)
        else there(host, record)
      },
      [here, there]
    ),
    recordOf: useCallback((session) => listed(session) ?? came.current.get(paneId(session)), [listed])
  }
}
