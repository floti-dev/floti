import { createContext } from 'react'
import type { HostChoice } from '../HostSwitch'
import type { SettingsSectionId } from '../SettingsSections'

/** Where a page of Settings stands: the computers to pick from, and the ways to its other pages. */
export interface SettingsPlace {
  /** The computers a page's values can be shown for; undefined while there is one. */
  choice?: HostChoice | undefined
  /** Opens another page. */
  onOpen?: ((id: SettingsSectionId) => void) | undefined
}

export const SettingsPlaceContext = createContext<SettingsPlace>({})
