import { settingsSectionNamed } from '@floti/ui'
import { expect, it } from 'vitest'
import { FIRST_PAGE, keepSettingsPage, lastSettingsPage } from './settingsPage'

/** Storage that keeps what it is given. */
function kept(): Pick<Storage, 'getItem' | 'setItem'> {
  const all = new Map<string, string>()
  return { getItem: (key) => all.get(key) ?? null, setItem: (key, value) => void all.set(key, value) }
}

it('opens Settings on Appearance the first time, and on the last page after that', () => {
  const storage = kept()
  expect(lastSettingsPage(settingsSectionNamed, storage)).toBe('appearance')
  keepSettingsPage('terminal', storage)
  expect(lastSettingsPage(settingsSectionNamed, storage)).toBe('terminal')
})

it('opens on Appearance where the page kept is none, or storage cannot be used', () => {
  const storage = kept()
  storage.setItem('floti.settings.page', 'gone')
  expect(lastSettingsPage(settingsSectionNamed, storage)).toBe(FIRST_PAGE)
  const refused = (): never => {
    throw new Error('refused')
  }
  const broken = { getItem: refused, setItem: refused }
  expect(() => keepSettingsPage('terminal', broken)).not.toThrow()
  expect(lastSettingsPage(settingsSectionNamed, broken)).toBe(FIRST_PAGE)
})
