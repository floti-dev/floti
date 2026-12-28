import type { Page } from '@playwright/test'
import { GROUP_OWNER_PREFIX, type SavedPaneNode } from '@floti/core'
import {
  closePanel,
  dropOn,
  expect,
  expectPanels,
  focusedPanel,
  groupBar,
  groupRow,
  handleOf,
  nameGroup,
  keepClearOfCursor,
  keptArrangements,
  named,
  panel,
  restartKeepingSessions,
  sessionRow,
  startSession,
  terminalText,
  test,
  typeLine
} from './desktop'

/** How the panels on show are arranged, once written down. */
const savedRoot = async (window: Page): Promise<SavedPaneNode | undefined> =>
  (await keptArrangements(window))[0]?.layout.tiled.root

/** The saved arrangement by shape, each panel as 1: `row(1, column(1, 1))`. */
async function savedShape(window: Page): Promise<string> {
  const root = await savedRoot(window)
  const shape = (node: SavedPaneNode): string =>
    'axis' in node ? `${node.axis}(${node.children.map(shape).join(', ')})` : String(node.panes.length)
  return root === undefined ? 'none' : shape(root)
}

/** The saved root split's first share, or null for no split. */
async function savedFirstShare(window: Page): Promise<number | null> {
  const root = await savedRoot(window)
  return root !== undefined && 'axis' in root ? (root.sizes[0] ?? null) : null
}

test('two sessions side by side, and the one waiting on an answer is marked', async ({ desktop }) => {
  const { window } = desktop
  await startSession(window, 'alpha')
  await startSession(window, 'beta', { beside: true })
  await expectPanels(window, ['alpha', 'beta'])
  const [alpha, beta] = [panel(window, 'alpha'), panel(window, 'beta')]

  await typeLine(beta, '/wait')
  await expect(beta.getByText(/^Needs you/)).toBeVisible()
  await expect(alpha.getByText(/^Needs you/)).toHaveCount(0)
  await expect(sessionRow(window, 'beta', 'needs you')).toBeVisible()
  await expect(sessionRow(window, 'alpha', 'idle')).toBeVisible()
  await expect(window.getByRole('contentinfo').getByRole('button', { name: '1 needs you' })).toBeVisible()

  await beta.getByRole('textbox', { name: 'Terminal input' }).press('y')
  await expect(sessionRow(window, 'beta', 'idle')).toBeVisible()
  await expect(beta.getByText(/^Needs you/)).toHaveCount(0)
  await expect(window.getByRole('contentinfo')).toContainText('2 idle')
})

test('a session opens where it was left, and one dragged from the sidebar or by its header stands where it is dropped', async ({
  desktop
}) => {
  const { window } = desktop
  await startSession(window, 'alpha')
  // A session started on its own takes the place of what was on show, which its row brings back.
  await startSession(window, 'beta')
  await expectPanels(window, ['beta'])
  await sessionRow(window, 'alpha').click()
  await expectPanels(window, ['alpha'])

  // beta's row to alpha's right side.
  const [alpha, beta] = [panel(window, 'alpha'), panel(window, 'beta')]
  await dropOn(sessionRow(window, 'beta'), alpha, 'right')
  await expectPanels(window, ['alpha', 'beta'])
  await expect.poll(() => savedShape(window)).toBe('row(1, 1)')
  expect((await beta.boundingBox())!.x).toBeGreaterThan((await alpha.boundingBox())!.x)

  // By its header to alpha's foot: one over the other.
  await dropOn(handleOf(beta), alpha, 'bottom')
  await expect.poll(() => savedShape(window)).toBe('column(1, 1)')
  const [above, below] = [(await alpha.boundingBox())!, (await beta.boundingBox())!]
  expect(below.x).toBe(above.x)
  expect(below.y).toBeGreaterThanOrEqual(above.y + above.height)

  // With the keyboard, on its handle: over alpha.
  await beta.getByRole('button', { name: 'Move beta' }).press('ArrowUp')
  await expect.poll(async () => (await beta.boundingBox())!.y).toBeLessThan((await alpha.boundingBox())!.y)

  // The drag is over: nothing is left lying over the panels to catch a click,
  // and the session that moved is still a working terminal.
  await beta.locator('.xterm-screen').click()
  await expect(focusedPanel(window)).toHaveAccessibleName(named('beta'))
  await typeLine(beta, '/wait')
  await expect(sessionRow(window, 'beta', 'needs you')).toBeVisible()
})

test('a divider is dragged to resize the panels either side, and the arrangement survives a restart', async ({
  desktop,
  world
}) => {
  await startSession(desktop.window, 'alpha')
  await startSession(desktop.window, 'beta', { beside: true })
  await expect.poll(() => savedShape(desktop.window)).toBe('row(1, 1)')

  await keepClearOfCursor(desktop)
  const before = (await panel(desktop.window, 'alpha').boundingBox())!
  const divider = (await desktop.window.getByRole('separator', { name: 'Between alpha and beta' }).boundingBox())!
  const { mouse } = desktop.window
  await mouse.move(divider.x + divider.width / 2, divider.y + divider.height / 2)
  await mouse.down()
  await mouse.move(divider.x + divider.width / 2 + 60, divider.y + divider.height / 2, { steps: 8 })
  await mouse.up()
  const after = (await panel(desktop.window, 'alpha').boundingBox())!
  expect(Math.round(after.width - before.width)).toBe(60)

  // Written down once the gesture is over, and drawn the same way next time.
  await expect.poll(() => savedFirstShare(desktop.window)).toBeGreaterThan(0.53)
  await restartKeepingSessions(desktop, world)
  await expectPanels(desktop.window, ['alpha', 'beta'])
  const restored = (await panel(desktop.window, 'alpha').boundingBox())!
  expect(Math.abs(restored.width - after.width)).toBeLessThanOrEqual(1)
})

test('two sessions side by side are a group, which is named as it is made and is there again with both after a restart', async ({
  desktop,
  world
}) => {
  const alpha = await startSession(desktop.window, 'alpha')
  await typeLine(panel(desktop.window, 'alpha'), 'draft the schema')
  await expect.poll(() => terminalText(desktop.window, alpha)).toContain('You said: draft the schema')
  await startSession(desktop.window, 'beta', { beside: true })

  await nameGroup(desktop.window, 'Schema work')
  await expectPanels(desktop.window, ['alpha', 'beta'])
  await expect(groupRow(desktop.window, 'Schema work')).toHaveAccessibleName('Schema work, 2 sessions')

  // One named by a person stays with one session, and has the other again once it is put beside it.
  await closePanel(desktop.window, 'beta')
  await expectPanels(desktop.window, ['alpha'])
  await expect(groupRow(desktop.window, 'Schema work')).toHaveAccessibleName('Schema work, 1 session')
  await dropOn(sessionRow(desktop.window, 'beta'), panel(desktop.window, 'alpha'), 'right')
  await expect(groupRow(desktop.window, 'Schema work')).toHaveAccessibleName('Schema work, 2 sessions')
  await expect.poll(() => savedShape(desktop.window)).toBe('row(1, 1)')
  expect((await keptArrangements(desktop.window))[0]?.owner.startsWith(GROUP_OWNER_PREFIX)).toBe(true)

  await restartKeepingSessions(desktop, world)
  await expect(groupBar(desktop.window, 'Schema work')).toBeVisible()
  await expectPanels(desktop.window, ['alpha', 'beta'])
  await expect(groupRow(desktop.window, 'Schema work')).toHaveAccessibleName('Schema work, 2 sessions')
  await expect.poll(() => terminalText(desktop.window, alpha)).toContain('You said: draft the schema')
})
