import {
  test as base,
  expect,
  _electron as electron,
  type ElectronApplication,
  type Locator,
  type Page
} from '@playwright/test'
import { execFileSync } from 'node:child_process'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import type { OwnArrangements } from '../src/shared/ipc'
import { removeShims } from '../test/overlay-world'
import { createWorld, disposeWorld, fakeClaudeLogs, repoRoot, seedSettings, type FakeClaudeLog, type World } from '../test/world'

export { expect }

export interface Desktop {
  app: ElectronApplication
  window: Page
}

/** Starts the built app into a world. `pnpm test:e2e` builds it first. */
export async function launchDesktop(world: World): Promise<Desktop> {
  const desktop = join(repoRoot(), 'packages', 'desktop')
  const app = await electron.launch({
    args: [desktop],
    cwd: desktop,
    // Main records the channels each page uses over IPC (`ipc-recorder.ts`),
    // and the desktop's copies and pastes use a clipboard of the run's own,
    // never the system's that the person at the computer is using
    // (`desktopClipboard` in `main/clipboard.ts`).
    env: { ...world.env, FLOTI_RECORD_IPC: '1', FLOTI_RUN_CLIPBOARD: '1' }
  })
  const window = await app.firstWindow()
  await window.waitForLoadState('domcontentloaded')
  return { app, window }
}

/** Where a launch's overlay shims are built: the local host's launch folders. */
export const shimFolderOf = (world: World): string => join(world.dataDir, 'host', 'data', 'launches')

/**
 * Unlinks the overlay shims the local host's launches built in a world: they
 * hold links into the world's workspace, and a link is never walked when the
 * world is removed.
 */
export function removeHostShims(world: World): void {
  const launches = join(world.dataDir, 'host', 'data', 'launches')
  if (!existsSync(launches)) return
  for (const launch of readdirSync(launches)) removeShims(join(launches, launch, 'overlays'))
}

/** A host log line naming a process the host ran: its own start, or a session keeper it started or took back. */
const HOST_LOG_PID = /floti host \S+ started at .*, process (\d+)|session keeper, process (\d+)\b/

/**
 * Every process a world's hosts ran, by pid, and every fake `claude` run in
 * it: what the world's files stay open in while it runs. Each host writes its
 * own pid, and each keeper's, into the host logs inside the world.
 */
export function worldProcesses(world: World): number[] {
  const pids = new Set(fakeClaudeLogs(world).map((log) => log.pid))
  const hostFolder = join(world.dataDir, 'host')
  if (existsSync(hostFolder)) {
    for (const entry of readdirSync(hostFolder, { recursive: true, withFileTypes: true })) {
      if (!entry.isFile() || !/^host\.log(\.\d+)?$/.test(entry.name)) continue
      for (const line of readFileSync(join(entry.parentPath, entry.name), 'utf8').split(/\r?\n/)) {
        const match = HOST_LOG_PID.exec(line)
        const pid = Number(match?.[1] ?? match?.[2])
        if (pid > 0) pids.add(pid)
      }
    }
  }
  return [...pids]
}

/**
 * A test with a fresh world, seeded and torn down around it. `desktop` is the app,
 * launched once; a test that restarts it calls `relaunch`.
 *
 * The world goes only once nothing it ran is still running: the app's quit
 * ends the sessions, then the keeper and the host exit by themselves, and
 * until they have, Windows refuses to delete the files they hold. A test that
 * leaves something running fails here, naming its pids.
 */
export const test = base.extend<{
  world: World
  desktop: Desktop
  relaunch: () => Promise<Desktop>
}>({
  // eslint-disable-next-line no-empty-pattern
  world: async ({}, use) => {
    const world = createWorld()
    seedSettings(world)
    await use(world)
    await expect
      .poll(() => worldProcesses(world).filter(processAlive), { message: 'what the world ran has exited' })
      .toEqual([])
    removeHostShims(world)
    disposeWorld(world)
  },
  desktop: async ({ world }, use) => {
    const current = await launchDesktop(world)
    await use(current)
    await current.app.close()
  },
  relaunch: async ({ world, desktop }, use) => {
    let latest = desktop
    await use(async () => {
      await latest.app.close()
      latest = await launchDesktop(world)
      Object.assign(desktop, latest)
      return latest
    })
  }
})

interface TerminalReport {
  key: string
  /** The rows as the program wrote them, a row xterm wrapped joined to the one before. */
  text: string
  attached: boolean
}

/**
 * What a session's terminal shows, read through the window's read-only
 * terminal inspector, since xterm paints to a canvas. A line wider than the
 * panel reads whole, as the program wrote it.
 */
export async function terminalText(window: Page, sessionId: number): Promise<string> {
  const sessions = await window.evaluate(
    () => (window as unknown as { __flotiTerminals: () => { sessions: TerminalReport[] } }).__flotiTerminals().sessions
  )
  return sessions.find((s) => s.key === String(sessionId))?.text ?? ''
}

/** `name` as it stands in a pattern. */
const literal = (name: string): string => name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

/** What names a thing in the window: its whole name, or a pattern where only the start of it is known. */
export type Named = string | RegExp

/** What has `name` in its header: after it stands what tells it apart and the state it is in. */
export const named = (name: Named): RegExp => (typeof name === 'string' ? new RegExp(`^${literal(name)}(, |$)`) : name)

/** A panel, by the name in its header. */
export const panel = (window: Page, name: Named): Locator =>
  window.getByRole('region', { name: named(name) }).and(window.locator('[data-panel]'))

/** Every panel on show. */
export const panels = (window: Page): Locator => window.locator('[data-panel]')

/** The panel the keyboard is in. */
export const focusedPanel = (window: Page): Locator => panels(window).and(window.locator('[aria-current="true"]'))

/** Expects exactly these panels on show, by name and in any order. */
export async function expectPanels(window: Page, names: readonly string[]): Promise<void> {
  await expect(panels(window)).toHaveCount(names.length)
  for (const name of names) await expect(panel(window, name)).toBeVisible()
}

/** A page that lies over the panels: Settings, a project, a conversation being read. */
export const page = (window: Page, name: Named): Locator =>
  window.getByRole('region', { name: named(name) }).filter({ has: window.getByRole('heading', { level: 1, name, exact: true }) })

/** A session's row in the sidebar, by its name and, when it matters, the state it says. */
export function sessionRow(window: Page, name: string, state?: string): Locator {
  const start = state === undefined ? `^${literal(name)}, ` : `^${literal(name)}, ${literal(state)}(,|$)`
  return window.getByRole('navigation', { name: 'Groups and sessions' }).getByRole('button', { name: new RegExp(start) })
}

/** A child session, a command or a web page among the capsules of `panel`, by its name. */
export const capsule = (panel: Locator, name: string): Locator =>
  panel
    .getByRole('region', { name: /^(Child sessions and commands|Web pages)$/ })
    .getByRole('button', { name: new RegExp(`^${literal(name)}, `) })

/** The bar over a group's panels, which has its name. */
export const groupBar = (window: Page, name: string): Locator => window.getByRole('group', { name: `Group ${name}`, exact: true })

/** A group's row in the sidebar. */
export const groupRow = (window: Page, name: string): Locator =>
  window.getByRole('region', { name: 'Groups', exact: true }).getByRole('button', { name: new RegExp(`^${literal(name)}, `) })

/** Keeps the sessions on show as a group. */
export async function keepAsGroup(window: Page, name: string): Promise<void> {
  const form = window.getByRole('form', { name: 'New group' })
  await form.getByRole('button', { name: 'Keep as group' }).click()
  await form.getByRole('textbox', { name: 'Group name' }).fill(name)
  await form.getByRole('button', { name: 'Keep as group' }).click()
  await expect(groupBar(window, name)).toBeVisible()
}

/** The picker of what opens beside `panel`, from its header, once its field has the keyboard. */
export async function pickBeside(panel: Locator): Promise<Locator> {
  await panel.getByRole('button', { name: 'Open beside' }).click()
  const picker = panel.page().getByRole('dialog', { name: 'Open beside' })
  await expect(picker.getByRole('combobox', { name: 'Open beside' })).toBeFocused()
  return picker
}

/** Opens something new beside `panel`. */
export async function openBeside(panel: Locator, what: 'Terminal' | 'Session' | 'Web page' | 'Files'): Promise<void> {
  const picker = await pickBeside(panel)
  await picker.getByRole('group', { name: 'New' }).getByRole('option', { name: named(what) }).click()
}

/** Picks an entry of `panel`'s own menu, behind its three dots. */
export async function choose(panel: Locator, entry: string): Promise<void> {
  await panel.getByRole('button', { name: 'More', exact: true }).click()
  await panel.page().getByRole('menu', { name: 'More' }).getByRole('menuitem', { name: entry, exact: true }).click()
}

/** Closes a panel, which ends nothing that runs in it. */
export async function closePanel(window: Page, name: string): Promise<void> {
  await panel(window, name).getByRole('button', { name: `Close ${name}`, exact: true }).click()
  await expect(panel(window, name)).toHaveCount(0)
}

/** What a panel is dragged by: its name in its header. */
export const handleOf = (panel: Locator): Locator => panel.getByRole('heading', { level: 2 }).first()

/** Drags a panel, by its handle, or a session's row onto a panel, letting go near one of its edges. */
export async function dropOn(dragged: Locator, onto: Locator, edge: 'left' | 'right' | 'top' | 'bottom'): Promise<void> {
  const box = await onto.boundingBox()
  if (box === null) throw new Error('the panel is not on screen')
  const { width, height } = box
  const at = {
    left: { x: 12, y: height / 2 },
    right: { x: width - 12, y: height / 2 },
    top: { x: width / 2, y: 12 },
    bottom: { x: width / 2, y: height - 12 }
  }[edge]
  await dragged.dragTo(onto, { targetPosition: at })
}

/** A place on the rail. */
export const destination = (window: Page, name: Named): Locator =>
  window.getByRole('navigation', { name: 'Destinations' }).getByRole('button', { name, exact: true })

/** The arrangements this device keeps, the one used last first. */
export const keptArrangements = (window: Page): Promise<OwnArrangements['kept']> =>
  window.evaluate(
    async () =>
      (
        await (
          window as unknown as { desktop: { invoke: (channel: 'ownArrangements:read') => Promise<OwnArrangements> } }
        ).desktop.invoke('ownArrangements:read')
      ).kept
  )

/** The session id behind a session's panel, which the desktop keys its terminals by. */
export async function sessionIdOf(window: Page, name: Named): Promise<number> {
  const id = await panel(window, name).getAttribute('data-panel')
  const match = /^session:(\d+)$/.exec(id ?? '')
  if (!match) throw new Error(`no session's panel named ${String(name)} (found ${String(id)})`)
  return Number(match[1])
}

/** The fake CLI's record of the run started in `cwd`, once it exists. */
export async function claudeRunIn(world: World, cwd: string): Promise<FakeClaudeLog> {
  let found: FakeClaudeLog | undefined
  await expect
    .poll(() => {
      found = fakeClaudeLogs(world).find((log) => log.cwd.toLowerCase() === cwd.toLowerCase())
      return found !== undefined
    })
    .toBe(true)
  return found as FakeClaudeLog
}

/** Opens the launcher with Ctrl+N, from wherever the keyboard is, and returns it once its field has the keyboard. */
export async function openLauncher(window: Page): Promise<Locator> {
  // Heard by the app once it has mounted; a press that lands before then is dropped.
  await expect(window.getByRole('navigation', { name: 'Destinations' })).toBeVisible()
  await window.keyboard.press('ControlOrMeta+n')
  const launcher = window.getByRole('dialog', { name: 'New session' })
  await expect(launcher.getByRole('combobox', { name: 'Folder' })).toBeFocused()
  return launcher
}

/** Opens the launcher and types a project's name, which highlights its row and draws the row's actions. */
export async function findProject(window: Page, project: string): Promise<{ launcher: Locator; row: Locator }> {
  const launcher = await openLauncher(window)
  await launcher.getByRole('combobox', { name: 'Folder' }).fill(project)
  const row = launcher.getByRole('listbox', { name: 'Folders' }).getByRole('option', { name: project, exact: true })
  await expect(row).toHaveAttribute('aria-selected', 'true')
  return { launcher, row }
}

/**
 * Starts a session in a project from the launcher and waits for it to be
 * ready. It is shown on its own, or `beside` what is on show.
 */
export async function startSession(window: Page, project: string, { beside = false } = {}): Promise<number> {
  const { launcher } = await findProject(window, project)
  await window.keyboard.press(beside ? 'ControlOrMeta+Enter' : 'Enter')
  await expect(launcher).toBeHidden()
  await expect(panel(window, project).getByText('idle', { exact: true })).toBeAttached()
  return sessionIdOf(window, project)
}

/** Opens a project's page from its row in the launcher. */
export async function openProject(window: Page, project: string): Promise<Locator> {
  const { row } = await findProject(window, project)
  await row.getByRole('button', { name: `Open ${project}`, exact: true }).click()
  await expect(page(window, project)).toBeVisible()
  return page(window, project)
}

/** Opens Files on a project, from its row in the launcher, and returns its tree. */
export async function openFiles(window: Page, project: string): Promise<Locator> {
  const { row } = await findProject(window, project)
  await row.getByRole('button', { name: `Files of ${project}`, exact: true }).click()
  await expect(panel(window, 'Files')).toContainText(project)
  return panel(window, 'Files').getByRole('group', { name: 'Project files' })
}

/** Shows a web page: the one on show, or an empty one beside what is, or in a group of its own. */
export async function openBrowser(window: Page): Promise<void> {
  if ((await window.getByRole('combobox', { name: 'Address' }).count()) > 0) return
  const beside = panels(window).getByRole('button', { name: 'Open beside' })
  if ((await beside.count()) > 0) return openBeside(panels(window).first(), 'Web page')
  const groups = window.getByRole('region', { name: 'Groups', exact: true })
  await groups.getByRole('button', { name: 'New group' }).click()
  await groups.getByRole('textbox', { name: 'Group name' }).fill('Web')
  await groups.getByRole('textbox', { name: 'Group name' }).press('Enter')
  await groupBar(window, 'Web').getByRole('button', { name: 'Add panel' }).click()
  await window
    .getByRole('dialog', { name: 'Add panel' })
    .getByRole('option', { name: named('Web page') })
    .click()
}

/** Opens a session's Details from its row in the sidebar. */
export async function openDetails(window: Page, name: string): Promise<Locator> {
  await sessionRow(window, name).click({ button: 'right' })
  await window.getByRole('menuitem', { name: 'Details', exact: true }).click()
  const details = window.getByRole('dialog', { name: `Details of ${name}` })
  await expect(details).toBeVisible()
  return details
}

/**
 * Opens History's palette with Ctrl+H (Ctrl on every OS, a focused terminal
 * included) and returns it once its search field has the keyboard.
 *
 * The window must have drawn its rail first: Ctrl+H is heard by the app once
 * it has mounted, and a press that lands before then is dropped, as it would
 * be for a person.
 */
export async function openHistory(window: Page): Promise<Locator> {
  await expect(window.getByRole('navigation', { name: 'Destinations' })).toBeVisible()
  await window.keyboard.press('Control+h')
  const palette = window.getByRole('dialog', { name: 'History' })
  await expect(palette.getByRole('combobox', { name: 'Search History' })).toBeFocused()
  return palette
}

/** Types a line into the terminal shown in `panel` and presses Enter. */
export async function typeLine(panel: Locator, text: string): Promise<void> {
  await panel.getByRole('textbox', { name: 'Terminal input' }).pressSequentially(text)
  await panel.page().keyboard.press('Enter')
}

/**
 * Moves the desktop's window clear of the system cursor before a test holds a divider
 * down, without moving the cursor: it is the person's at the machine.
 *
 * Playwright's mouse is not the system's. Whenever what is under the resting
 * cursor changes (a browser page standing down, say), Windows sends the window
 * a move at that cursor with no button held, and a divider takes a buttonless
 * move as a release made outside the window (`PaneGrid.tsx`), so a press the
 * test holds would end wherever the cursor happened to rest over the window.
 * The window keeps its size, so what the test measures is unchanged, and goes
 * to whichever side of the cursor has more room, past the screen's edge if it
 * must.
 */
export async function keepClearOfCursor(desktop: Desktop): Promise<void> {
  await desktop.app.evaluate(({ BrowserWindow, screen }) => {
    const win = BrowserWindow.getAllWindows().find((candidate) => candidate.isVisible())
    if (win === undefined) throw new Error('no visible Floti window')
    const cursor = screen.getCursorScreenPoint()
    const under = (b: Electron.Rectangle): boolean =>
      cursor.x >= b.x && cursor.x < b.x + b.width && cursor.y >= b.y && cursor.y < b.y + b.height
    const bounds = win.getBounds()
    if (!under(bounds)) return
    const area = screen.getDisplayNearestPoint(cursor).workArea
    const margin = 16
    const leftRoom = cursor.x - area.x
    const rightRoom = area.x + area.width - cursor.x
    win.setBounds({ ...bounds, x: leftRoom >= rightRoom ? cursor.x - margin - bounds.width : cursor.x + margin })
    if (under(win.getBounds())) throw new Error(`the window could not be moved clear of the cursor at ${String(cursor.x)},${String(cursor.y)}`)
  })
}

/** The text on the run's own clipboard, which the desktop's copies write and its pastes read. */
export const runClipboard = (desktop: Desktop): Promise<string> =>
  desktop.app.evaluate(() => (globalThis as unknown as { __flotiRunClipboard: { readText(): string } }).__flotiRunClipboard.readText())

/** Whether a web contents' address is the browser's menu layer (`layer.html`). */
const isMenuLayer = (url: string): boolean => new URL(url, 'file:///').pathname.endsWith('/layer.html')

/**
 * The browser's menu layer: a view of its own above the browser's pages, where
 * the browser's menus and the address list are drawn over the live page.
 * Playwright sees it as a page of its own once it has loaded.
 */
export async function menuLayer(desktop: Desktop): Promise<Page> {
  let found: Page | undefined
  await expect
    .poll(() => {
      found = desktop.app.windows().find((candidate) => isMenuLayer(candidate.url()))
      return found !== undefined
    })
    .toBe(true)
  return found as Page
}

/** Closes the desktop's window the way its close button or Alt+F4 does. */
export const closeWindow = (app: ElectronApplication): Promise<void> =>
  app.evaluate(({ BrowserWindow }) => {
    BrowserWindow.getAllWindows()
      .find((win) => win.isVisible())
      ?.close()
  })

/**
 * Clicks an answer that quits the desktop. The page clicks it once this call has
 * returned: Playwright fails any action whose page closes under it. The desktop's
 * exit is then awaited on its main process, since a host it leaves running
 * holds the stdio Playwright's own close event waits on.
 */
export const answer = (button: Locator): Promise<void> =>
  button.evaluate((element) => {
    setTimeout(() => (element as HTMLElement).click(), 0)
  })

/** The pid of the desktop's main process: `app.process()` is the launcher Playwright started. */
export const mainPid = (desktop: Desktop): Promise<number> => desktop.app.evaluate(() => process.pid)

/** The `floti` programs a process started, by pid: the host and the bridge. */
export function flotiChildren(parent: number): number[] {
  if (process.platform === 'win32') {
    const out = execFileSync(
      'powershell.exe',
      [
        '-NoProfile',
        '-Command',
        `Get-CimInstance Win32_Process -Filter "ParentProcessId=${String(parent)} AND Name='floti.exe'" | ForEach-Object { $_.ProcessId }`
      ],
      { encoding: 'utf8' }
    )
    return out
      .split(/\r?\n/)
      .map((line) => Number(line.trim()))
      .filter((pid) => pid > 0)
  }
  const out = execFileSync('ps', ['-A', '-o', 'pid=,ppid=,comm='], { encoding: 'utf8' })
  return out
    .split('\n')
    .map((line) => line.trim().split(/\s+/))
    .filter(([, ppid, comm]) => Number(ppid) === parent && (comm ?? '').endsWith('floti'))
    .map(([pid]) => Number(pid))
}

/** Which of the `floti` processes `pids` is a host (`floti host`), told from a bridge by its command line. */
export function flotiHostsAmong(pids: readonly number[]): number[] {
  if (pids.length === 0) return []
  const listing =
    process.platform === 'win32'
      ? execFileSync(
          'powershell.exe',
          [
            '-NoProfile',
            '-Command',
            `Get-CimInstance Win32_Process -Filter "Name='floti.exe'" | ForEach-Object { "$($_.ProcessId) $($_.CommandLine)" }`
          ],
          { encoding: 'utf8' }
        )
      : execFileSync('ps', ['-A', '-o', 'pid=,args='], { encoding: 'utf8' })
  const hosts = new Set<number>()
  for (const line of listing.split(/\r?\n/)) {
    const match = /^\s*(\d+)\s+(.*)$/.exec(line)
    if (match !== null && /floti(\.exe)?"?\s+host(\s|$)/.test(match[2] ?? '')) hosts.add(Number(match[1]))
  }
  return pids.filter((pid) => hosts.has(pid))
}

/** Whether a process is still running. `EPERM` means it exists and is not ours to signal. */
export function processAlive(pid: number): boolean {
  try {
    process.kill(pid, 0)
    return true
  } catch (err) {
    return (err as NodeJS.ErrnoException).code === 'EPERM'
  }
}

/** Waits until this device has kept an arrangement with session `id` in it, as the one used last. */
export const expectKept = (window: Page, id: number): Promise<void> =>
  expect
    .poll(async () => JSON.stringify((await keptArrangements(window))[0]?.layout ?? null))
    .toContain(`"id":${String(id)}`)

/** Quits by the question's Quit and keep sessions running, and starts the app again in the same world. */
export async function restartKeepingSessions(desktop: Desktop, world: World): Promise<void> {
  const main = await mainPid(desktop)
  await closeWindow(desktop.app)
  await answer(
    desktop.window
      .getByRole('alertdialog', { name: /^Quitting Floti ends / })
      .getByRole('button', { name: 'Quit and keep sessions running' })
  )
  await expect.poll(() => processAlive(main)).toBe(false)
  Object.assign(desktop, await launchDesktop(world))
}
