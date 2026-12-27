import type { Page } from '@playwright/test'
import {
  choose,
  closePanel,
  expect,
  expectPanels,
  findProject,
  openBeside,
  openProject,
  panel,
  sessionRow,
  test,
  typeLine
} from './desktop'

/**
 * A terminal: a plain shell in a folder, with no agent in it, opened from the
 * launcher or from a panel's Open beside. Each is a shell of its own, runs on
 * when its panel is closed, and is ended from its menu. A project's own
 * terminal, on its page, is the host's shell in the project's folder, kept
 * across a reload.
 */

/** What the window's terminal inspector says of a shell; see `describeShellTerminals`. */
interface ShellReport {
  path: string
  /** The rows as the shell wrote them, a row xterm wrapped joined to the one before. */
  text: string
}

async function shells(window: Page): Promise<ShellReport[]> {
  return window.evaluate(
    () => (window as unknown as { __flotiTerminals: () => { shells: ShellReport[] } }).__flotiTerminals().shells
  )
}

const panelShells = async (window: Page): Promise<ShellReport[]> =>
  (await shells(window)).filter((shell) => shell.path.startsWith('terminal:'))

/** How many times `text` is in `screen`. */
const count = (screen: string, text: string): number => screen.split(text).length - 1

test('a terminal runs a plain shell in the chosen folder, one per panel, until it is ended, and a project’s own terminal is drawn again after a reload', async ({
  desktop,
  world
}) => {
  const { window } = desktop

  // From the launcher: Alt+Enter on a folder opens a terminal there, not a session.
  const { launcher } = await findProject(window, 'alpha')
  await window.keyboard.press('Alt+Enter')
  await expect(launcher).toBeHidden()
  await expectPanels(window, ['alpha'])
  const terminals = panel(window, 'alpha')
  await expect(terminals.getByText('Terminal · alpha')).toBeVisible()

  const cwd = `cwd=${world.projects.alpha}`
  const printed = async (): Promise<string> => (await panelShells(window)).map((shell) => shell.text).join('\n')
  await typeLine(terminals, 'node -e "console.log(\'cwd=\' + process.cwd())"')
  await expect.poll(printed).toContain(cwd)
  // Nothing about it is a session.
  await expect(window.getByRole('contentinfo')).toContainText('No sessions running')

  // Beside it: the same folder again is a second shell, not the first.
  await expect(terminals.getByText('Terminal · alpha')).toBeVisible()
  await openBeside(terminals, 'Terminal')
  await expect(terminals).toHaveCount(2)
  await expect.poll(async () => (await panelShells(window)).length).toBe(2)

  // Ending one leaves the other.
  await choose(terminals.last(), 'End terminal')
  await expect(terminals).toHaveCount(1)
  await expect.poll(async () => (await panelShells(window)).length).toBe(1)

  // Closing the panel ends nothing: its row in the sidebar brings the same shell back.
  await closePanel(window, 'alpha')
  await sessionRow(window, 'alpha').click()
  await expect(terminals).toBeVisible()
  await expect.poll(printed).toContain(cwd)
  await choose(terminals, 'End terminal')
  await expect(terminals).toHaveCount(0)
  await expect(sessionRow(window, 'alpha')).toHaveCount(0)

  // The project's own shell, on its page.
  const projectText = async (): Promise<string> =>
    (await shells(window))
      .filter((shell) => shell.path.toLowerCase() === world.projects.alpha.toLowerCase())
      .map((shell) => shell.text)
      .join('\n')
  // Its folder's name, as the shell in the project's folder prints it.
  await typeLine(
    await openProject(window, 'alpha'),
    `node -e "console.log('here=' + require('path').basename(process.cwd()))"`
  )
  const cwdLine = 'here=alpha'
  await expect.poll(projectText).toContain(cwdLine)

  await window.reload()
  const project = await openProject(window, 'alpha')
  // Drawn from the host's screen, once.
  await expect.poll(projectText).toContain(cwdLine)
  expect(count(await projectText(), cwdLine)).toBe(1)
  await typeLine(project, 'node -e "console.log(\'again=\' + (6 * 7))"')
  await expect.poll(projectText).toContain('again=42')
  expect(count(await projectText(), cwdLine)).toBe(1)
})
