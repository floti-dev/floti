import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, startSession, test as base } from './desktop'

/**
 * The rail starts a piece of work; the tab it leaves open carries on with it.
 * Clicking a tab points an open sidebar at the list it belongs to, at the
 * tab's own row, so nobody goes back to the rail for it. Only the rail opens
 * a put-away sidebar; a tab click leaves it put away.
 */

const test = base.extend({
  world: async ({ world }, use) => {
    mkdirSync(join(world.projects.alpha, 'src'))
    writeFileSync(join(world.projects.alpha, 'src', 'app.ts'), 'export {}\n')
    await use(world)
  }
})

test('clicking a tab points an open sidebar at it and leaves a closed one closed', async ({ desktop }) => {
  const { window } = desktop
  const rail = (id: string) => window.locator(`[data-rail="${id}"]`)
  const sections = window.getByRole('navigation', { name: 'Settings sections' })
  const files = window.getByRole('group', { name: 'Project files' })
  const sessions = window.getByRole('navigation', { name: 'Projects and sessions' })
  const profiles = window.getByRole('button', { name: 'Import a profile' })

  await startSession(window, 'alpha')
  await rail('settings').click()
  await expect(sections).toBeVisible()

  // A file opened from the tree, then its folder folded away behind it.
  await rail('files').click()
  await files.getByRole('button', { name: /^src\b/ }).click()
  await files.getByRole('button', { name: /^app\.ts/ }).dblclick()
  await expect(window.getByRole('tab', { name: 'app.ts' })).toBeVisible()
  await files.getByRole('button', { name: /^src\b/ }).click()
  await expect(files.getByRole('button', { name: /^app\.ts/ })).toHaveCount(0)

  // Settings' tab brings its sections back, from another view.
  await rail('profiles').click()
  await expect(profiles).toBeVisible()
  await window.getByRole('tab', { name: 'Settings' }).click()
  await expect(sections).toBeVisible()
  await expect(profiles).toHaveCount(0)

  // The file's tab brings the tree, with the folder holding it open again.
  await window.getByRole('tab', { name: 'app.ts' }).click()
  await expect(files.getByRole('button', { name: /^app\.ts/ })).toHaveAttribute('aria-current', 'true')

  // Put away from the rail, the sidebar stays away through tab clicks...
  await rail('files').click()
  await expect(files).toHaveCount(0)
  await window.getByRole('tab', { name: 'alpha, ready' }).click()
  await window.getByRole('tab', { name: 'app.ts' }).click()
  await expect(files).toHaveCount(0)
  await expect(sessions).toHaveCount(0)
  await expect(sections).toHaveCount(0)

  // ...until the rail opens it.
  await rail('sessions').click()
  await window.getByRole('tab', { name: 'alpha, ready' }).click()
  await expect(sessions.getByRole('button', { name: 'alpha, ready' })).toHaveAttribute('aria-current', 'true')

  // A tab with no list of its own leaves the sidebar where it was.
  await rail('browser').click()
  await rail('profiles').click()
  await expect(profiles).toBeVisible()
  await window.getByRole('tablist', { name: 'Open tabs' }).getByRole('tab', { name: 'Browser', exact: true }).click()
  await expect(profiles).toBeVisible()
})
