import type { SettingsSectionId } from '@floti/ui'

/** The page of Settings last shown on this device, which it opens on again. */
const KEY = 'floti.settings.page'
/** The one it opens on the first time. */
export const FIRST_PAGE: SettingsSectionId = 'appearance'

type Kept = Pick<Storage, 'getItem' | 'setItem'>

/** `named` reads an id as the page it is now, or null: one kept by another version may name none. */
export function lastSettingsPage(named: (id: string) => SettingsSectionId | null, kept: Kept = window.localStorage): SettingsSectionId {
  try {
    const id = kept.getItem(KEY)
    return (id !== null && named(id)) || FIRST_PAGE
  } catch {
    // Storage that cannot be read remembers nothing.
    return FIRST_PAGE
  }
}

export function keepSettingsPage(id: SettingsSectionId, kept: Kept = window.localStorage): void {
  try {
    kept.setItem(KEY, id)
  } catch {
    // The page is only not remembered.
  }
}
