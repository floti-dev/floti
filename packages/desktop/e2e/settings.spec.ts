import type { Locator, Page } from '@playwright/test'
import { destination, expect, expectPanels, focusedPanel, named, page, panel, startSession, test } from './desktop'

/** A section of Settings, picked in its page the way a person picks it. */
const section = (window: Page, name: string): Locator =>
  window.getByRole('navigation', { name: 'Settings sections' }).getByRole('button', { name, exact: true })

test('the gear opens Settings over the panels with its sections beside it, Ctrl+Tab goes round the panels from inside a terminal, and a setting changed there survives a restart', async ({
  desktop,
  relaunch
}) => {
  const { window } = desktop
  await startSession(window, 'alpha')
  await startSession(window, 'beta', { beside: true })

  await destination(window, 'Settings').click()
  await expect(page(window, 'Settings')).toBeVisible()
  await expectPanels(window, [])
  // The pages, the first of them shown.
  await expect(section(window, 'Appearance')).toHaveAttribute('aria-current', 'page')
  await expect(window.getByRole('heading', { level: 2, name: 'Appearance' })).toBeVisible()
  await section(window, 'Terminal').click()
  await expect(window.getByRole('heading', { level: 2, name: 'Terminal' })).toBeVisible()
  await window.getByRole('button', { name: 'Close Settings' }).click()
  await expectPanels(window, ['alpha', 'beta'])

  // Bound in capture on the window, so a terminal with the focus does not eat it.
  await panel(window, 'alpha').getByRole('textbox', { name: 'Terminal input' }).focus()
  await expect(focusedPanel(window)).toHaveAccessibleName(named('alpha'))
  for (const next of ['beta', 'alpha']) {
    await window.keyboard.press('Control+Tab')
    await expect(focusedPanel(window)).toHaveAccessibleName(named(next))
    await expect(panel(window, next).getByRole('textbox', { name: 'Terminal input' })).toBeFocused()
  }

  await destination(window, 'Settings').click()
  await section(window, 'Appearance').click()
  const compact = window.getByRole('radiogroup', { name: 'List and header spacing' }).getByRole('radio', { name: 'Compact' })
  await compact.click()
  await expect(compact).toBeChecked()

  const next = (await relaunch()).window
  await destination(next, 'Settings').click()
  await section(next, 'Appearance').click()
  await expect(next.getByRole('radiogroup', { name: 'List and header spacing' }).getByRole('radio', { name: 'Compact' })).toBeChecked()
})
