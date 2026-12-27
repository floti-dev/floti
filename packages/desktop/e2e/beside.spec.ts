import { fakeClaudeLogs, seedProfile } from '../test/world'
import { claudeRunIn, expect, expectPanels, openBeside, panel, sessionRow, startSession, test as base } from './desktop'

/**
 * Open beside, in a panel's header: what kind of thing first, then that thing,
 * next to the panel. The world gets a profile rooted at beta before the app
 * starts, so there is one to start from the menu.
 */
const test = base.extend({
  world: async ({ world }, use) => {
    seedProfile(world, {
      name: 'betakit',
      root: world.projects.beta,
      overlays: [],
      access: [],
      models: {},
      efforts: {},
      permissionMode: null,
      agent: null,
      mcp: [],
      openingPrompt: null,
      pinnedOrder: null
    })
    await use(world)
  }
})

test('Open beside puts a session, a profile’s session or a web page next to the panel it was asked from', async ({
  desktop,
  world
}) => {
  const { window } = desktop
  await startSession(window, 'alpha')
  const alpha = panel(window, 'alpha')

  await openBeside(alpha, 'Session')
  await window.getByRole('menu', { name: 'Session beside' }).getByRole('menuitem', { name: /^Claude Code/ }).click()
  const popover = window.getByRole('dialog', { name: 'New session' })
  const folder = popover.getByRole('combobox', { name: 'Folder' })
  await expect(folder).toBeFocused()
  // On the folder the panel is about, until another is chosen.
  await expect(folder).toHaveValue(world.projects.alpha)
  await folder.selectOption({ label: 'beta' })
  // The profile follows the folder until one is chosen.
  await expect(popover.locator('[data-launch-sentence]')).toContainText('with the betakit profile')
  await popover.getByRole('combobox', { name: 'Profile' }).selectOption({ label: 'No profile' })
  await expect(popover.locator('[data-launch-sentence]')).not.toContainText('profile')
  await popover.getByRole('button', { name: 'Start session' }).click()

  await expect(popover).toBeHidden()
  await expectPanels(window, ['alpha', 'beta'])
  await expect(sessionRow(window, 'beta', 'idle')).toBeVisible()
  await claudeRunIn(world, world.projects.beta)

  // A profile, one click: it runs in its own folder.
  await openBeside(alpha, 'Session')
  await window.getByRole('menu', { name: 'Session beside' }).getByRole('menuitem', { name: 'Profile session' }).click()
  await window.getByRole('menu', { name: 'Start a profile' }).getByRole('menuitem', { name: /^betakit/ }).click()
  await expectPanels(window, ['alpha', 'beta', 'betakit'])
  await expect(sessionRow(window, 'betakit', 'idle')).toBeVisible()
  await expect
    .poll(() => fakeClaudeLogs(world).filter((log) => log.cwd.toLowerCase() === world.projects.beta.toLowerCase()).length)
    .toBe(2)

  // A web page is an empty one with the caret in its address bar.
  await openBeside(alpha, 'Web page')
  await expectPanels(window, ['alpha', 'beta', 'betakit', 'New page'])
  await expect(panel(window, 'New page').getByRole('combobox', { name: 'Address' })).toBeFocused()
})
