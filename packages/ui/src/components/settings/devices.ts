import type { ReactNode } from 'react'

/** A device attached to a computer's host now. */
export interface SettingsAttachedDevice {
  fingerprint: string
  name: string
  /** Whether it is connected from another computer than the host's. */
  away: boolean
  /** When its first open connection there was welcomed, as RFC 3339 text. */
  since: string
}

/** A phone a host lets in because it was added by a code. */
export interface SettingsPhone {
  /** Its fingerprint, the one it is attached under while it is connected. */
  id: string
  name: string
  /** When it was last connected, as RFC 3339 text. */
  lastSeen: string
}

/** Who reaches one computer's host, as Computers & phones draws it. */
export interface SettingsDevicesHost {
  id: string
  name: string
  /** Whether the host runs on this computer: This PC's. */
  thisComputer: boolean
  /** This device's fingerprint there, from the host's welcome; its row is marked. */
  thisDevice: string | null
  /** Who is attached now; null until the host has said. */
  attached: readonly SettingsAttachedDevice[] | null
  /** The phones added there by a code; null on a host that knows none, or has not said. */
  phones: readonly SettingsPhone[] | null
  /** Why who is attached cannot be shown. */
  error: string | null
}

export interface DevicesSettingsProps {
  /** Each host connected now, This PC first. */
  hosts: readonly SettingsDevicesHost[]
  /** Closes every connection of `device` to host `host`; answers the sentence to show when it could not. */
  onDisconnect: (host: string, device: SettingsAttachedDevice) => Promise<string | null>
  /** Takes the phone `id` off host `host`'s list; answers the sentence to show when it could not. */
  onRemovePhone: (host: string, id: string) => Promise<string | null>
  /** The dialog that adds a phone to host `host`, mounted while it is open. */
  renderAddPhone: (host: string, onClose: () => void) => ReactNode
}
