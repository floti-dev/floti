import { useEffect, useRef } from 'react'
import { bridgeFor } from './bridge'

/**
 * Calls `changed` whenever one of `hosts` says `agents:changed`: an agent file
 * changed, or a read behind an earlier answer found a program or its models.
 * Whoever shows what `agents:list` answered asks it again here. Call it before
 * the effect that first asks, so that nothing told in between is missed.
 */
export function useAgentsChanged(hosts: readonly string[], changed: (host: string) => void): void {
  const latest = useRef(changed)
  useEffect(() => {
    latest.current = changed
  })
  const key = hosts.join('\n')
  useEffect(() => {
    if (key === '') return undefined
    const offs = key.split('\n').map((host) => bridgeFor(host).on('agents:changed', () => latest.current(host)))
    return () => {
      for (const off of offs) off()
    }
  }, [key])
}
