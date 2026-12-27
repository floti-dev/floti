import { seedProfile } from '../test/world'
import { claudeRunIn, expect, openBeside, panel, panels, pickBeside, startSession, test as base } from './desktop'

/**
 * Open beside, in a panel's header, and V and H after the panel key: one picker
 * for what stands next to the panel. The world gets a profile rooted at beta
 * before the app starts, so there is one to start.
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

test('the picker puts a session, a file or a web page next to the panel it was asked from, and Escape gives the keyboard back', async ({
  desktop,
  world
}) => {
  const { window } = desktop
  await startSession(window, 'alpha')
  const alpha = panel(window, 'alpha')

  // Session is the launcher, on the folder in front, and its session goes beside.
  await openBeside(alpha, 'Session')
  const launcher = window.getByRole('dialog', { name: 'New session' })
  await launcher.getByRole('combobox', { name: 'Folder' }).fill('beta')
  await expect(launcher.locator('[data-launch-sentence]')).toContainText('with the betakit profile')
  await window.keyboard.press('Enter')
  await expect(launcher).toBeHidden()
  await expect(panels(window)).toHaveCount(2)
  await claudeRunIn(world, world.projects.beta)

  // A few letters and Enter, after the panel key and V.
  await alpha.getByRole('textbox', { name: 'Terminal input' }).focus()
  await window.keyboard.press('Control+Space')
  await window.keyboard.press('v')
  const picker = window.getByRole('dialog', { name: 'Open beside' })
  await picker.getByRole('combobox', { name: 'Open beside' }).fill('README')
  await expect(picker.getByRole('option', { name: /^README\.md, File/ })).toHaveAttribute('aria-selected', 'true')
  await window.keyboard.press('Enter')
  await expect(panel(window, 'README.md')).toBeVisible()

  // Escape opens nothing.
  await alpha.getByRole('textbox', { name: 'Terminal input' }).focus()
  await pickBeside(alpha)
  await window.keyboard.press('Escape')
  await expect(picker).toBeHidden()
  await expect(panels(window)).toHaveCount(3)

  // A web page is an empty one with the caret in its address bar.
  await openBeside(alpha, 'Web page')
  await expect(panel(window, 'New page').getByRole('combobox', { name: 'Address' })).toBeFocused()
})
