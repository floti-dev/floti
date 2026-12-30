import { createContext, type ComponentType, type SVGProps } from 'react'
import type { HostChoice } from '../HostSwitch'
import type { SettingsSectionId } from '../SettingsSections'

/** Where a page of Settings stands: the computers to pick from, and the ways to its other pages. */
export interface SettingsPlace {
  /** The computers a page's values can be shown for; undefined while there is one. */
  choice?: HostChoice | undefined
  /** Opens another page. */
  onOpen?: ((id: SettingsSectionId) => void) | undefined
  /** Whether the setting `id` is the one a result led to. Says so once. */
  arrive?: ((id: string) => boolean) | undefined
}

export const SettingsPlaceContext = createContext<SettingsPlace>({})

/** What a row is drawn with where it is a result of the search. */
export interface SettingResult {
  icon: ComponentType<SVGProps<SVGSVGElement>>
  /** What was typed, word by word. */
  terms: readonly string[]
  /** The computer it is kept on, said beside its name where another is picked. */
  computer?: string | undefined
  /** Opens the row on its page. */
  onOpen: () => void
}

/** Null on a page. */
export const SettingResultContext = createContext<SettingResult | null>(null)
