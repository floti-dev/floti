import { useCallback, useEffect, useState } from 'react'
import { LOCAL_HOST_KEY, type SessionResources } from '@floti/core/types'

export const NO_RESOURCES: ReadonlyMap<number, SessionResources> = new Map()

/**
 * Has the hosts look at their sessions' processes and ports while something
 * here shows them: the sessions pane, which shows every host's, and a chat's
 * side, which tells its own host. A look reads the whole machine, so nobody
 * looking costs nothing.
 */
export function useResourceWatch(paneOpen: boolean, local: (on: boolean) => void, away: (on: boolean) => void): (host: string, on: boolean) => void {
  const [looking, setLooking] = useState({ local: 0, away: 0 })
  const isLocal = paneOpen || looking.local > 0
  const isAway = paneOpen || looking.away > 0
  useEffect(() => {
    if (!isLocal) return
    local(true)
    return () => local(false)
  }, [isLocal, local])
  useEffect(() => {
    if (!isAway) return
    away(true)
    return () => away(false)
  }, [isAway, away])
  return useCallback((host, on) => {
    const at = host === LOCAL_HOST_KEY ? 'local' : 'away'
    setLooking((now) => ({ ...now, [at]: Math.max(0, now[at] + (on ? 1 : -1)) }))
  }, [])
}
