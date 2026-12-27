import { useCallback, useEffect, useRef, useState } from 'react'
import { LOCAL_HOST_KEY, type SessionResources } from '@floti/core/types'

export const NO_RESOURCES: ReadonlyMap<number, SessionResources> = new Map()

/**
 * Has a host look at its sessions' processes and ports while something here
 * shows them: a chat's side and a session's Details, which each tell their own
 * host. A look reads the whole machine, so nobody looking costs nothing.
 */
export function useResourceWatch(local: (on: boolean) => void, away: (host: string, on: boolean) => void): (host: string, on: boolean) => void {
  /** How many here look at each host. */
  const [looking, setLooking] = useState<ReadonlyMap<string, number>>(new Map())
  const told = useRef(new Set<string>())
  const tell = useCallback(
    (host: string, on: boolean) => {
      if (on) told.current.add(host)
      else told.current.delete(host)
      if (host === LOCAL_HOST_KEY) local(on)
      else away(host, on)
    },
    [local, away]
  )
  useEffect(() => {
    for (const host of looking.keys()) if (!told.current.has(host)) tell(host, true)
    for (const host of [...told.current]) if (!looking.has(host)) tell(host, false)
  }, [looking, tell])
  useEffect(() => {
    const hosts = told.current
    return () => {
      for (const host of [...hosts]) tell(host, false)
    }
  }, [tell])
  return useCallback((host, on) => {
    setLooking((now) => {
      const next = new Map(now)
      const count = (now.get(host) ?? 0) + (on ? 1 : -1)
      if (count > 0) next.set(host, count)
      else next.delete(host)
      return next
    })
  }, [])
}
