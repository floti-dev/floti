import { createElement, useCallback, useEffect, useRef, useState } from 'react'
import { LOCAL_HOST_KEY, LOCAL_HOST_LABEL, type RemoteHost } from '@floti/core/types'
import type { DevicesSettingsProps, SettingsDevicesHost } from '@floti/ui'
import type { HostConnection } from '../../../shared/host/client'
import type * as P from '../../../shared/host/protocol'
import { AddPhone } from './AddPhone'
import type { AttachedUpdate, Devices, DevicesHostRef } from './host/devices'
import type { Phones } from './host/phones'
import type { RemoteHostView } from './host/remoteHosts'

/**
 * Settings > Computers & phones, wired: This PC's host first, then each host on another
 * computer that is connected now, in the order they were added; a host that
 * is not connected now is not listed. Who is attached to each comes from its
 * `devices:attached` subscription, held while the section is on screen, so a
 * device that attaches or leaves shows up or goes without a click. The phones
 * added there come the same way, from `phones:state`.
 */

export interface DevicesSettingsDeps {
  devices: Devices
  phones: Phones
  /** Copies text; resolves false when the clipboard refused it. */
  copy: (text: string) => Promise<boolean>
  /** The window's own connection to this PC's host. */
  localConnection: () => Promise<HostConnection>
  /** The window's own connection to a host on another computer. */
  remoteConnection: (id: string) => Promise<HostConnection>
}

/** The hosts Settings > Computers & phones lists: This PC, then each connected host on another computer, in the order added. */
export function devicesHosts(
  deps: Pick<DevicesSettingsDeps, 'localConnection' | 'remoteConnection'>,
  hosts: readonly RemoteHost[],
  view: Readonly<Record<string, RemoteHostView>>
): DevicesHostRef[] {
  const connected = hosts.filter((host) => view[host.id]?.connection?.state === 'connected')
  return [
    {
      id: LOCAL_HOST_KEY,
      name: LOCAL_HOST_LABEL,
      connection: deps.localConnection
    },
    ...connected.map((host) => ({
      id: host.id,
      name: host.name,
      connection: () => deps.remoteConnection(host.id)
    }))
  ]
}

/** One host as the section draws it, from what its watch last heard. */
export function hostView(
  ref: Pick<DevicesHostRef, 'id' | 'name'>,
  update: AttachedUpdate | undefined,
  phones: readonly P.AddedPhone[] | null
): SettingsDevicesHost {
  return {
    id: ref.id,
    name: ref.name,
    thisComputer: ref.id === LOCAL_HOST_KEY,
    thisDevice: update?.ok === true ? update.thisDevice : null,
    attached:
      update?.ok === true
        ? update.devices.map(({ fingerprint, name, away, since }) => ({
            fingerprint,
            name,
            away,
            since
          }))
        : null,
    phones: phones?.map(({ id, name, lastSeenAt }) => ({ id, name, lastSeen: lastSeenAt })) ?? null,
    error: update?.ok === false ? update.message : null
  }
}

export function useDevicesSettings(
  deps: DevicesSettingsDeps,
  shown: boolean,
  hosts: readonly RemoteHost[],
  view: Readonly<Record<string, RemoteHostView>>
): DevicesSettingsProps {
  const [attached, setAttached] = useState<Readonly<Record<string, AttachedUpdate>>>({})
  const [added, setAdded] = useState<Readonly<Record<string, readonly P.AddedPhone[] | null>>>({})
  const refs = devicesHosts(deps, hosts, view)
  // Watched again only when the set of hosts changes, not on every render.
  const key = refs.map((ref) => `${ref.id}\u0000${ref.name}`).join('\u0001')
  const current = useRef(refs)
  // Kept current after each render, before the watches below read it.
  useEffect(() => {
    current.current = refs
  })
  const { devices, phones, copy } = deps

  useEffect(() => {
    if (!shown) return
    const stops = current.current.flatMap((ref) => [
      devices.watchAttached(ref, (update) => setAttached((before) => ({ ...before, [ref.id]: update }))),
      phones.watch(ref, (list) => setAdded((before) => ({ ...before, [ref.id]: list })))
    ])
    return () => {
      for (const stop of stops) stop()
      setAttached({})
      setAdded({})
    }
  }, [shown, key, devices, phones])

  const onDisconnect = useCallback<DevicesSettingsProps['onDisconnect']>(
    async (id, device) => {
      const ref = current.current.find((entry) => entry.id === id)
      if (ref === undefined) return 'That host is no longer connected.'
      const done = await devices.disconnect(ref, device.fingerprint)
      return done.ok ? null : done.message
    },
    [devices]
  )

  const onRemovePhone = useCallback<DevicesSettingsProps['onRemovePhone']>(
    async (id, phone) => {
      const ref = current.current.find((entry) => entry.id === id)
      if (ref === undefined) return 'That host is no longer connected.'
      const done = await phones.remove(ref, phone)
      return done.ok ? null : done.message
    },
    [phones]
  )

  const renderAddPhone: DevicesSettingsProps['renderAddPhone'] = (id, onClose) => {
    const host = refs.find((entry) => entry.id === id)
    if (host === undefined) return null
    return createElement(AddPhone, { phones, host, thisComputer: id === LOCAL_HOST_KEY, onCopy: copy, onClose })
  }

  return {
    hosts: refs.map((ref) => hostView(ref, attached[ref.id], added[ref.id] ?? null)),
    onDisconnect,
    onRemovePhone,
    renderAddPhone
  }
}
