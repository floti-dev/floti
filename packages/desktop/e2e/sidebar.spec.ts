import { destination, expect, expectPanels, sessionRow, startSession, test } from './desktop'

/** The sidebar's list of sessions: found by name, opened from its row, put away and brought back from the rail. */
test('a session is found in the sidebar by its name and opened from its row', async ({ desktop }) => {
  const { window } = desktop
  await startSession(window, 'alpha')
  await startSession(window, 'beta')
  await expect(sessionRow(window, 'beta')).toHaveAttribute('aria-current', 'true')

  const search = window.getByRole('textbox', { name: 'Find group or session' })
  await search.fill('alp')
  await expect(sessionRow(window, 'beta')).toHaveCount(0)
  await sessionRow(window, 'alpha').click()
  await expectPanels(window, ['alpha'])
  await expect(sessionRow(window, 'alpha')).toHaveAttribute('aria-current', 'true')
  await search.fill('')
  await expect(sessionRow(window, 'beta')).toBeVisible()

  await destination(window, 'Sessions').click()
  await expect(sessionRow(window, 'alpha')).toHaveCount(0)
  await destination(window, 'Sessions').click()
  await expect(sessionRow(window, 'alpha')).toBeVisible()
})
