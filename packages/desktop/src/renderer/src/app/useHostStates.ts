import { useEffect, useMemo, useState } from 'react'
import type { DesktopBridge, EventChannel, EventPayload } from '../../../shared/ipc'
import { bridgeFor } from './bridge'

/**
 * What each of `hosts` last said on `channel`, a state a host tells whole on
 * every change and as null while it does not say. One that does not say has
 * no entry.
 */
export function useHostStates<K extends EventChannel>(
  channel: K,
  hosts: readonly string[],
  bridges: (host: string) => DesktopBridge = bridgeFor
): ReadonlyMap<string, NonNullable<EventPayload<K>>> {
  const [told, setTold] = useState<ReadonlyMap<string, NonNullable<EventPayload<K>>>>(new Map())
  // Followed again only when the set of hosts changes, not on every render.
  const key = hosts.join('\u0000')
  const followed = useMemo(() => (key === '' ? [] : key.split('\u0000')), [key])
  useEffect(() => {
    const tell = (host: string, state: EventPayload<K>): void =>
      setTold((before) => {
        const next = new Map(before)
        if (state === null || state === undefined) next.delete(host)
        else next.set(host, state)
        return next
      })
    const stops = followed.map((host) => bridges(host).on(channel, (state) => tell(host, state)))
    return () => {
      for (const stop of stops) stop()
      setTold(new Map())
    }
  }, [channel, followed, bridges])
  return told
}

/** Whether `host` has said anything on `channel` yet, be it that it cannot say. */
export function useHasAnswered(channel: EventChannel, host: string, bridges: (host: string) => DesktopBridge = bridgeFor): boolean {
  const [answered, setAnswered] = useState(false)
  useEffect(() => bridges(host).on(channel, () => setAnswered(true)), [channel, host, bridges])
  return answered
}
