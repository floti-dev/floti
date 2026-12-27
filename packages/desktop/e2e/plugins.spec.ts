import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import type { Frame, Locator, Page } from '@playwright/test'
import type { FlotiBridge } from '@floti-dev/plugin-sdk'
import { bearerOf, callTool, readMcpConfig, rpc, rpcResult, toolNames } from '../test/mcp-client'
import { HOST_TEST_SEAL_MARKER, hostDataOf } from '../test/world'
import {
  claudeRunIn,
  destination,
  expect,
  expectPanels,
  focusedPanel,
  handleOf,
  keptArrangements,
  panel as panelNamed,
  panels,
  sessionRow,
  startSession,
  test as base,
  type Desktop
} from './desktop'
import { startBrowserFixture } from './browser-fixture'
import { TOKEN, installSample, pluginFrame, startServer, type SampleFixture } from './plugin-fixture'

/**
 * Plugins, through the real window: the sample plugin (`examples/sample-plugin`)
 * against a sample server on this machine. Its rail panel, a page of its own, its
 * background module, the secret it asks for, the programs and service it runs,
 * and what the desktop holds it to - the hosts it may reach, the shortcuts it may not
 * keep, the process it may crash without taking the desktop with it.
 *
 * The sample's pages are on `floti-plugin://sample/`
 * with `window.floti`, and its background is a module the host runs, read
 * here through what it does - the badge, the status bar item, a command's
 * effect and the tools' answers.
 *
 * The detail is in `main/plugins/*.test.ts` and the relay's and bridge's own
 * tests; these are the workflows.
 */

const test = base.extend<{ sample: SampleFixture; sampleRegistered: boolean }>({
  // False leaves the sample's folder unregistered, for a test that adds it.
  sampleRegistered: [true, { option: true }],
  sample: [
    // eslint-disable-next-line no-empty-pattern
    async ({}, use) => {
      const server = await startServer()
      await use({ dir: '', server })
      await server.close()
    },
    { scope: 'test' }
  ],
  // Registered before the app starts, as a folder added in an earlier run is:
  // the first connect copies it to the host.
  world: async ({ world, sample, sampleRegistered }, use) => {
    sample.dir = installSample(world, sample.server, 'sample plugin', sampleRegistered)
    await use(world)
  }
})

/** The sample page's `window.floti`, in a frame's `evaluate`. */
type PluginWindow = Window & { floti: FlotiBridge }
/** The desktop's window and its routed bridge (`inspect.ts`), which asks for a host feature the way the window does. */
type FlotiWindow = Window & { __flotiRouted: { invoke: (channel: string, payload?: unknown) => Promise<unknown> } }

const statusItem = (ui: Page): Locator => ui.locator('[data-status-plugin="sample"]')
const rail = (ui: Page): Locator => ui.getByRole('navigation', { name: 'Destinations' })

async function openPanel(ui: Page): Promise<Frame> {
  await rail(ui).getByRole('button', { name: /^Sample/ }).click()
  return pluginFrame(ui, 'dist/panels/main.html')
}

/** The token stored the way Settings stores it, for tests that are not about storing it. */
async function storeToken(ui: Page, url: string): Promise<void> {
  await ui.evaluate(
    ({ token, host }) =>
      (window as unknown as FlotiWindow).__flotiRouted.invoke('secrets:save', {
        key: 'sample-token',
        value: token,
        hosts: [host],
        plugins: ['sample']
      }),
    { token: TOKEN, host: url }
  )
}

test('a plugin: its background module, a secret it asks for, its panel, badge, status and a page of its own in a panel', async ({
  desktop,
  sample,
  world
}) => {
  const ui = desktop.window

  // The background module runs with nothing of the plugin's on screen.
  await expect(statusItem(ui)).toHaveText('Sample: no token')

  // Its rail icon is drawn at the rail's size, as the desktop's own are: the icon is
  // what is left in the button once the badge, the dot and the 2px edge of a
  // current view are set aside.
  const iconSize = (button: Locator): Promise<number[][]> =>
    button.evaluate((element) =>
      [...element.children]
        .filter((child) => !child.matches('[data-rail-badge], [data-rail-attention]'))
        .map((child) => child.getBoundingClientRect())
        .filter((box) => box.width > 2)
        .map((box) => [box.width, box.height])
    )
  const sampleIcon = await iconSize(rail(ui).getByRole('button', { name: /^Sample/ }))
  expect(sampleIcon).toEqual(await iconSize(ui.locator('[data-rail="sessions"]')))
  expect(sampleIcon).toEqual([[20, 20]])

  const panel = await openPanel(ui)
  await panel.getByRole('button', { name: 'Add token' }).click()
  const dialog = ui.getByRole('dialog', { name: 'Sample needs sample-token' })
  await dialog.getByLabel('Value').fill(TOKEN)
  await dialog.getByRole('button', { name: 'Save' }).click()
  await expect(dialog).toBeHidden()

  await expect(panel.locator('[data-sample-item]')).toHaveCount(3)
  await expect(statusItem(ui)).toHaveText('2 unread')
  await expect(ui.locator('[data-rail-badge]')).toHaveText('2')
  await expect(panel.locator('[data-sample-service]')).toContainText('Hello from the service')

  // The host sealed the value with the key file its test data folder names,
  // never this user's credential store.
  expect(existsSync(join(hostDataOf(world), `${HOST_TEST_SEAL_MARKER}.key`))).toBe(true)

  // The value went to the server in place of the placeholder, and nothing
  // else ever arrived in that header.
  const authorizations = sample.server.requests.map((request) => request.authorization)
  expect(authorizations).toContain(`Bearer ${TOKEN}`)
  expect(authorizations.every((value) => value === null || value === `Bearer ${TOKEN}`)).toBe(true)
  expect(sample.server.requests.every((request) => request.cookie === null)).toBe(true)

  // floti.fetch reaches only the origins the manifest lists, and every
  // redirect is checked again.
  const outcomes = await panel.evaluate(
    async ({ base, port }) => {
      const { floti: bridge } = window as unknown as PluginWindow
      const attempt = async (url: string): Promise<string> => {
        try {
          const response = await bridge.fetch(url, { headers: { authorization: 'Bearer {{sample-token}}' } })
          return `ok ${String(response.status)} ${String(response.redirected)} ${response.url}`
        } catch (error) {
          return `refused ${String((error as { code?: unknown }).code)}`
        }
      }
      return {
        inside: await attempt(`${base}/redirect/inside`),
        outside: await attempt(`${base}/redirect/outside`),
        elsewhere: await attempt(`http://127.0.0.2:${String(port)}/items`),
        web: await attempt('https://example.com/'),
        // The page's own network is closed: floti.fetch is the only way out.
        direct: await fetch(`${base}/items`).then(
          () => 'reached',
          () => 'blocked'
        )
      }
    },
    { base: sample.server.url, port: sample.server.port }
  )
  // `not-declared` rather than `network` for 127.0.0.2, where nothing listens:
  // the hop was refused before anything was sent.
  expect(outcomes).toEqual({
    inside: `ok 200 true ${sample.server.url}/items`,
    outside: 'refused not-declared',
    elsewhere: 'refused not-declared',
    web: 'refused not-declared',
    direct: 'blocked'
  })

  // A page with parameters: the item it is about, under the item's own title.
  await panel.locator('[data-sample-item="2"]').click()
  await expect(panelNamed(ui, 'Second item')).toBeVisible()
  const tab = await pluginFrame(ui, 'dist/tabs/item.html')
  expect(await tab.evaluate(() => (window as unknown as PluginWindow).floti.context.params)).toEqual({ id: '2' })

  // Every page is drawn on the computer the plugin runs on, with the version
  // 2 bridge.
  const bridge = '[window.floti.onHostComputer, window.floti.apiVersion]'
  expect([await panel.evaluate(bridge), await tab.evaluate(bridge)]).toEqual([
    [true, 2],
    [true, 2]
  ])

  // A post on a BroadcastChannel reaches the plugin's other pages, and every
  // other channel of that name in the tab, but not the channel that posted
  // it. (That it reaches the background module is below: the module counts
  // again when the tab says it marked its item read.)
  const sent = { from: 'the tab', at: [1, 2] }
  await panel.evaluate(LISTEN('sample-e2e'))
  await tab.evaluate(
    `(() => {
      window.__posterHeard = []
      window.__siblingHeard = []
      window.__poster = new BroadcastChannel('sample-e2e')
      window.__poster.onmessage = (event) => window.__posterHeard.push(event.data)
      window.__sibling = new BroadcastChannel('sample-e2e')
      window.__sibling.onmessage = (event) => window.__siblingHeard.push(event.data)
      window.__poster.postMessage(${JSON.stringify(sent)})
      return true
    })()`
  )
  await expect.poll(() => panel.evaluate('window.__heard')).toEqual([sent])
  await expect.poll(() => tab.evaluate('window.__siblingHeard')).toEqual([sent])
  // The sibling heard the same delivery the poster would have.
  expect(await tab.evaluate('window.__posterHeard')).toEqual([])

  // A program from the manifest's `exec`, with the secret in its environment.
  await tab.getByRole('button', { name: 'Run echo' }).click()
  await expect(tab.locator('[data-sample-echo-output]')).toHaveText('{"args":["2"],"token":"set"}')

  // Reading it marked it read, and the tab said so on the plugin's channel;
  // the background module heard it through the host, and the bar follows.
  await expect(statusItem(ui)).toHaveText('1 unread')
  await expect(ui.locator('[data-rail-badge]')).toHaveText('1')

  // What the service printed is in the plugin's log in Settings, and no run's
  // token (hex, from the OS) is anywhere in it.
  await rail(ui).getByRole('button', { name: 'Settings' }).click()
  await ui.getByRole('navigation', { name: 'Settings sections' }).getByRole('button', { name: 'Sample', exact: true }).click()
  const log = ui.locator('[data-plugin-log]')
  await expect(log).toContainText('sample service listening on')
  expect(await log.textContent()).not.toMatch(/[0-9a-f]{32}/)
})

test("Floti's shortcuts work from inside a plugin page, and its commands run from Ctrl+Shift+P", async ({
  desktop,
  sample
}) => {
  const ui = desktop.window
  await storeToken(ui, sample.server.url)
  const panel = await openPanel(ui)
  await expect(panel.locator('[data-sample-item]')).toHaveCount(3)

  // Focus is in the plugin's process: the key reaches the desktop only because the
  // page forwards what it did not handle.
  await panel.locator('[data-sample-item="1"]').focus()
  await ui.keyboard.press('ControlOrMeta+Shift+P')
  const palette = ui.getByRole('dialog', { name: 'Run a command' })
  await expect(palette).toBeVisible()
  // The desktop's own two commands are listed before the plugin's two.
  await expect(palette.getByRole('option')).toHaveText([/History/, /Redraw terminal/, /New item/, /Refresh items/])

  await ui.keyboard.type('new')
  await ui.keyboard.press('Enter')
  await expect(palette).toBeHidden()
  const form = await pluginFrame(ui, 'dist/tabs/item.html')
  await form.getByLabel('Title').fill('From the palette')
  await form.getByRole('button', { name: 'Create' }).click()

  await expect(panelNamed(ui, 'From the palette')).toBeVisible()
  expect(sample.server.items.map((item) => item.title)).toContain('From the palette')

  // The tab it opens reads the new item, which marks it read and says so on
  // the plugin's channel; the background module asks the server again and
  // counts the two unread items there were before.
  const created = sample.server.items.find((item) => item.title === 'From the palette')
  await expect.poll(() => created?.read).toBe(true)
  const markedAt = sample.server.requests.findIndex((request) => request.method === 'POST' && request.path.endsWith('/read'))
  await expect
    .poll(() => sample.server.requests.slice(markedAt + 1).some((request) => request.method === 'GET' && request.path.startsWith('/items?')))
    .toBe(true)
  await expect(statusItem(ui)).toHaveText('2 unread')

  // A command with no tab is the background module's. An item added on the
  // server behind the plugin's back is counted only once something asks the
  // server again, and the module's refresh command does.
  sample.server.items.push({ id: '9', title: 'Added on the server', body: '', read: false, created: Date.now() })
  await ui.keyboard.press('ControlOrMeta+Shift+P')
  await expect(palette).toBeVisible()
  await ui.keyboard.type('refresh')
  await ui.keyboard.press('Enter')
  await expect(palette).toBeHidden()
  await expect(statusItem(ui)).toHaveText('3 unread')
  await expect(ui.locator('[data-rail-badge]')).toHaveText('3')
})

/**
 * Runs `script` in the desktop's window, or in the frame at `frameUrl`, through the
 * main process. Once a plugin frame's process ends, Playwright counts the whole
 * page as crashed and drives it no further, though the desktop's own process is fine.
 */
function inDesktop<T>(desktop: Desktop, script: string, frameUrl?: string): Promise<T> {
  return desktop.app.evaluate(
    async ({ BrowserWindow }, { script, frameUrl }) => {
      const win = BrowserWindow.getAllWindows()[0]
      if (win === undefined) throw new Error('no Floti window')
      if (frameUrl === undefined) return (await win.webContents.executeJavaScript(script)) as T
      const frame = win.webContents.mainFrame.framesInSubtree.find((f) => f.url.startsWith(frameUrl))
      return (frame === undefined ? null : await frame.executeJavaScript(script)) as T
    },
    { script, frameUrl }
  )
}

/** What a page records of a BroadcastChannel it listens on, in a page or a frame's `evaluate`. */
const LISTEN = (name: string): string =>
  `(() => { window.__heard = []; new BroadcastChannel(${JSON.stringify(name)}).onmessage = (event) => window.__heard.push(event.data); return true })()`

/**
 * Waits until the desktop's window holds no user activation: Chromium ends a click's
 * a few seconds after it. Asked through main, which grants none; Playwright's
 * `evaluate` counts as a gesture of its own, so a call made through it is
 * always "from a click".
 */
async function activationLapsed(desktop: Desktop): Promise<void> {
  await expect.poll(() => inDesktop<boolean>(desktop, 'navigator.userActivation.isActive')).toBe(false)
}

test('a plugin page that crashes says so in its own place, and Reload brings it back', async ({ desktop }) => {
  const ui = desktop.window
  // Loaded, with the desktop's bridge on the page.
  const panel = await openPanel(ui)
  const url = panel.url()

  // The page's process ends from outside, the way a renderer that runs out of
  // memory or is ended in Task Manager does.
  const pids = await desktop.app.evaluate(({ BrowserWindow }, url) => {
    const win = BrowserWindow.getAllWindows()[0]
    const frame = win?.webContents.mainFrame.framesInSubtree.find((f) => f.url.startsWith(url))
    if (win === undefined || frame === undefined) throw new Error(`no frame at ${url}`)
    const pids = { desktop: win.webContents.getOSProcessId(), plugin: frame.osProcessId }
    process.kill(pids.plugin)
    return pids
  }, url)
  // The plugin had a process of its own to lose.
  expect(pids.plugin).not.toBe(pids.desktop)

  await expect
    .poll(() => inDesktop<string>(desktop, `document.querySelector('[data-plugin-error]')?.textContent ?? ''`))
    .toContain('Sample stopped')

  // The desktop itself is untouched: Ctrl+H opens History over the window, and Escape closes it.
  const historyField = `document.querySelector('[role=combobox][aria-label="Search History"]') !== null`
  await inDesktop(desktop, `window.dispatchEvent(new KeyboardEvent('keydown', { key: 'h', ctrlKey: true }))`)
  await expect.poll(() => inDesktop<boolean>(desktop, historyField)).toBe(true)
  await inDesktop(desktop, `window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))`)
  await expect.poll(() => inDesktop<boolean>(desktop, historyField)).toBe(false)

  // The panel stays in the sidebar, still saying what happened.
  expect(await inDesktop<number>(desktop, `document.querySelectorAll('[data-plugin-error]').length`)).toBe(1)
  await inDesktop(
    desktop,
    `[...document.querySelectorAll('[data-plugin-error] button')].find((b) => b.textContent === 'Reload').click()`
  )
  await expect.poll(() => inDesktop<number>(desktop, `document.querySelectorAll('[data-plugin-error]').length`)).toBe(0)
  // A page again, in a process of its own, with the bridge on it.
  await expect.poll(() => inDesktop<string | null>(desktop, 'typeof floti', url)).toBe('object')
})

/**
 * Answers the next folder pickers main opens with `folders`, in order, as the
 * user choosing them would. A native dialog has no automation surface.
 */
async function chooseFolders(desktop: Desktop, folders: string[]): Promise<void> {
  await desktop.app.evaluate(({ dialog }, folders) => {
    const queue = [...folders]
    dialog.showOpenDialog = (() => {
      const next = queue.shift()
      return Promise.resolve(next === undefined ? { canceled: true, filePaths: [] } : { canceled: false, filePaths: [next] })
    }) as typeof dialog.showOpenDialog
  }, folders)
}

/**
 * The sample's background module is running: with no token stored, the first
 * thing it does is say so in the status bar.
 */
async function expectBackgroundRunning(ui: Page): Promise<void> {
  await expect(statusItem(ui)).toHaveText('Sample: no token')
}

async function openPluginSettings(ui: Page): Promise<void> {
  await rail(ui).getByRole('button', { name: 'Settings' }).click()
  await ui.locator('[data-settings-section-link="plugins"]').click()
}

test.describe('a plugin folder the user adds', () => {
  test.use({ sampleRegistered: false })

  test('a folder added in Settings > Plugins is read and listed, its rail icon, panel and background module appear, it is still there after a restart, and turning it off takes its surfaces away and on brings them back', async ({
    desktop,
    sample,
    relaunch
  }) => {
    let ui = desktop.window
    await openPluginSettings(ui)
    await expect(ui.locator('[data-plugin-row="sample"]')).toHaveCount(0)

    await chooseFolders(desktop, [sample.dir])
    await ui.locator('[data-plugin-add]').click()
    await expect(ui.locator('[data-plugin-row="sample"]')).toBeVisible()
    await expect(ui.locator('[data-plugin-add-error]')).toHaveCount(0)
    await expect(rail(ui).getByRole('button', { name: /^Sample/ })).toBeVisible()
    await openPanel(ui)
    await expectBackgroundRunning(ui)

    ui = (await relaunch()).window
    await expect(rail(ui).getByRole('button', { name: /^Sample/ })).toBeVisible()
    await expectBackgroundRunning(ui)
    await openPluginSettings(ui)
    await expect(ui.locator('[data-plugin-row="sample"]')).toBeVisible()

    // Its rail panel open and a page of its own, opened from the command palette.
    await openPanel(ui)
    await ui.keyboard.press('ControlOrMeta+Shift+P')
    await ui.keyboard.type('new item')
    await ui.keyboard.press('Enter')
    await pluginFrame(ui, 'dist/tabs/item.html')
    await expect(panels(ui)).toHaveCount(1)

    // Turned off, every surface of it goes, its pages included.
    await rail(ui).getByRole('button', { name: 'Settings' }).click()
    await ui.getByRole('navigation', { name: 'Settings sections' }).getByRole('button', { name: 'Sample', exact: true }).click()
    await ui.locator('[data-plugin-toggle]').click()
    await expect(ui.locator('[data-plugin-verdict="off"]')).toBeVisible()
    await expect(rail(ui).getByRole('button', { name: /^Sample/ })).toHaveCount(0)
    await expect(statusItem(ui)).toHaveCount(0)
    await expect.poll(() => ui.frames().filter((frame) => frame.url().startsWith('floti-plugin://sample/')).length).toBe(0)

    await ui.getByRole('button', { name: 'Close Settings' }).click()
    await expect(panels(ui)).toHaveCount(0)

    // Turned on, its background module starts again and says so.
    await rail(ui).getByRole('button', { name: 'Settings' }).click()
    await ui.locator('[data-plugin-toggle]').click()
    await expect(rail(ui).getByRole('button', { name: /^Sample/ })).toBeVisible()
    await expectBackgroundRunning(ui)
    await openPanel(ui)
  })
})

test("a session calls the plugin's tools, its background module answers, and turning them off in Settings takes them away", async ({
  desktop,
  sample,
  world
}) => {
  const ui = desktop.window
  await storeToken(ui, sample.server.url)
  await startSession(ui, 'alpha')

  // What the session was told: the plugin's own server, beside the desktop's, under
  // today's names, in a file in the host's own launch folder. Sessions can
  // start agents, use Floti's window and make artifacts by default, so the
  // host's own families for those are there too.
  const run = await claudeRunIn(world, world.projects.alpha)
  const file = run.argv[run.argv.indexOf('--mcp-config') + 1] ?? ''
  expect(file.toLowerCase().startsWith(join(world.dataDir, 'host').toLowerCase())).toBe(true)
  const config = readMcpConfig(file)
  expect(Object.keys(config.mcpServers).sort()).toEqual([
    'floti-agents',
    'floti-artifacts',
    'floti-browser',
    'floti-desktop',
    'floti-plugin-sample',
    'floti-sessions'
  ])
  const tools = config.mcpServers['floti-plugin-sample']
  if (tools === undefined) throw new Error(`no plugin server among ${Object.keys(config.mcpServers).join(', ')}`)
  // The one tool the manifest marks read-only is allowed without asking, by
  // the launch's rules that `floti hook` reads; the other asks.
  const rules = JSON.parse(readFileSync(join(run.launchDir ?? '', 'rules.json'), 'utf8')) as {
    rules: { allow?: string[] }
  }
  expect((rules.rules.allow ?? []).filter((rule) => rule.startsWith('tool(floti-plugin-sample/'))).toEqual([
    'tool(floti-plugin-sample/list_items)'
  ])
  const token = bearerOf(tools)
  expect(await toolNames(tools.url, token)).toEqual(['list_items', 'create_item'])
  // Asked as `claude` asks, with a protocol version and who is asking.
  const init = await rpcResult<{ instructions: string }>(tools.url, token, 'initialize', {
    protocolVersion: '2025-06-18',
    capabilities: {},
    clientInfo: { name: 'e2e', version: '1.0.0' }
  })
  expect(init.instructions).toContain('"Sample", a plugin the user added to Floti')
  expect(init.instructions).toContain('List them before adding one')

  // The background module answers, through the plugin's own network and secret.
  const unread = await callTool(tools.url, token, 'list_items', { unreadOnly: true })
  expect(unread.isError).toBe(false)
  expect(JSON.parse(unread.text)).toEqual([
    { id: '2', title: 'Second item', read: false },
    { id: '1', title: 'Welcome', read: false }
  ])
  const created = await callTool(tools.url, token, 'create_item', { title: 'From a session' })
  expect(created.isError).toBe(false)
  expect(JSON.parse(created.text)).toMatchObject({ title: 'From a session', read: false })
  expect(sample.server.items.map((item) => item.title)).toContain('From a session')
  expect(await callTool(tools.url, token, 'create_item', {})).toMatchObject({ isError: true, text: 'create_item needs a title.' })

  // The plugin's own surfaces show what the session did.
  await expect(statusItem(ui)).toHaveText('3 unread')
  const panel = await openPanel(ui)
  await expect(panel.getByText('From a session')).toBeVisible()

  // Turned off in Settings: gone from the running session at once.
  await rail(ui).getByRole('button', { name: 'Settings' }).click()
  await ui.getByRole('navigation', { name: 'Settings sections' }).getByRole('button', { name: 'Sample', exact: true }).click()
  const group = ui.locator('[data-settings-group="plugin-tools"]')
  await expect(group.locator('[data-plugin-tools] li')).toHaveCount(2)
  await expect(group.locator('[data-plugin-tool="list_items"] [data-plugin-tool-read-only]')).toHaveText('read-only')
  await expect(group.locator('[data-plugin-tool="create_item"] [data-plugin-tool-read-only]')).toHaveCount(0)
  await group.getByRole('switch', { name: 'Allow sessions to use these tools' }).click()
  await expect(group.getByRole('switch', { name: 'Allow sessions to use these tools' })).not.toBeChecked()
  expect((await rpc(tools.url, token, 'tools/list')).status).toBe(404)
  // The desktop's own tools are another family, and stay.
  const browser = config.mcpServers['floti-browser']
  if (browser === undefined) throw new Error('no browser server')
  expect((await rpc(browser.url, token, 'tools/list')).status).toBe(200)
})

/** The sample as a plugin that declares `pageStrip`: its pages open in a strip in one panel of its own. */
const stripTest = test.extend({
  world: async ({ world, sample }, use) => {
    const file = join(sample.dir, 'floti-plugin.json')
    const manifest = JSON.parse(readFileSync(file, 'utf8')) as Record<string, unknown>
    writeFileSync(file, JSON.stringify({ ...manifest, pageStrip: true }, null, 2))
    await use(world)
  }
})

stripTest('a plugin with a page strip opens its pages in one panel, which Ctrl+W closes page by page', async ({
  desktop,
  sample,
  relaunch
}) => {
  let ui = desktop.window
  await storeToken(ui, sample.server.url)
  const panel = await openPanel(ui)
  await expect(panel.locator('[data-sample-item]')).toHaveCount(3)
  const pages = (page: Page): Locator => page.getByRole('tablist', { name: 'Sample pages' })

  // The first page opens the plugin's one panel, named for the page in front. Double
  // clicks, so each page stays rather than standing as the preview.
  await panel.locator('[data-sample-item="2"]').dblclick()
  await expect(pages(ui).getByRole('tab')).toHaveText(['Second item'])
  await expectPanels(ui, ['Second item'])
  await expect(panelNamed(ui, 'Second item').getByText('Sample', { exact: true })).toBeVisible()
  const second = await pluginFrame(ui, 'dist/tabs/item.html')
  // Loaded, named and marked read by the page itself, so the name below is the last word.
  await expect(statusItem(ui)).toHaveText('1 unread')
  await second.evaluate(() => {
    ;(window as unknown as { marker: string }).marker = 'kept'
    ;(window as unknown as PluginWindow).floti.surface.setTitle('Second, renamed')
  })
  // setTitle names the page in the strip, and the panel by it.
  await expect(pages(ui).getByRole('tab')).toHaveText(['Second, renamed'])
  await expectPanels(ui, ['Second, renamed'])

  // A second page joins the strip rather than opening a panel.
  await panel.locator('[data-sample-item="1"]').dblclick()
  await expect(pages(ui).getByRole('tab')).toHaveText(['Second, renamed', 'Welcome'])
  await expectPanels(ui, ['Welcome'])
  await expect(pages(ui).getByRole('tab', { name: /Welcome/ })).toHaveAttribute('aria-selected', 'true')

  // The same item again brings its page forward, with the title asked for, and
  // the page behind kept running all along.
  await panel.locator('[data-sample-item="2"]').click()
  await expect(pages(ui).getByRole('tab')).toHaveText(['Second item', 'Welcome'])
  await expect(pages(ui).getByRole('tab', { name: /Second item/ })).toHaveAttribute('aria-selected', 'true')
  expect(await second.evaluate(() => (window as unknown as { marker?: string }).marker)).toBe('kept')

  // Reordered with the keyboard.
  await pages(ui).getByRole('tab', { name: /Second item/ }).press('ControlOrMeta+Shift+ArrowRight')
  await expect(pages(ui).getByRole('tab')).toHaveText(['Welcome', 'Second item'])

  // Written down with the arrangement, and back after a restart.
  const saved = async (): Promise<string> => JSON.stringify(await keptArrangements(ui))
  await expect.poll(saved).toMatch(/"kind":"plugin-pages".*"params":\{"id":"1"\}.*"params":\{"id":"2"\}/)
  ui = (await relaunch()).window
  await expect(pages(ui).getByRole('tab')).toHaveText(['Welcome', 'Second item'])
  await expect(pages(ui).getByRole('tab', { name: /Second item/ })).toHaveAttribute('aria-selected', 'true')

  // Ctrl+W closes the page in front, and the last page takes the panel with it.
  await pages(ui).getByRole('tab', { name: /Second item/ }).click()
  await ui.keyboard.press('ControlOrMeta+w')
  await expect(pages(ui).getByRole('tab')).toHaveText(['Welcome'])
  await ui.keyboard.press('ControlOrMeta+w')
  await expect(pages(ui)).toHaveCount(0)
  await expect(panels(ui)).toHaveCount(0)
})

test('a plugin page starts a session from a click, once the user has seen what it will run', async ({
  desktop,
  sample,
  world
}) => {
  const ui = desktop.window
  await storeToken(ui, sample.server.url)
  const panel = await openPanel(ui)
  await panel.locator('[data-sample-item="2"]').click()
  const item = await pluginFrame(ui, 'dist/tabs/item.html')
  await expect(item.locator('h1')).toHaveText('Second item')

  // Asked for without a click, it is refused before the desktop draws anything.
  await activationLapsed(desktop)
  const unasked = await inDesktop<string>(
    desktop,
    `floti.sessions.start({ cwd: ${JSON.stringify(world.projects.alpha)}, prompt: 'hello' }).then(() => 'started', (error) => error.code)`,
    item.url()
  )
  expect(unasked).toBe('not-allowed')

  const dialog = ui.getByRole('alertdialog', { name: 'Sample wants to start a session' })
  const field = (name: string): Locator => dialog.locator(`[data-plugin-session-field="${name}"] dd`)
  await item.locator('[data-sample-session-folder]').fill(world.projects.alpha)
  await item.locator('[data-sample-session-start]').click()

  // Everything that will run is on screen, and Cancel has the focus.
  await expect(field('folder')).toHaveText(world.projects.alpha)
  await expect(field('name')).toHaveText('Second item')
  await expect(field('prompt')).toHaveText('work on Second item')
  await expect(field('command')).toHaveText('claude -n "Second item" "work on Second item"')
  await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeFocused()
  await dialog.getByRole('button', { name: 'Cancel' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(item.locator('[data-sample-session-result]')).toHaveText('Cancelled.')
  await expect(ui.getByRole('textbox', { name: 'Terminal input' })).toHaveCount(0)

  // Started, it is a session like any other, with the message as its first.
  await item.locator('[data-sample-session-start]').click()
  await dialog.getByRole('button', { name: 'Start session' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(focusedPanel(ui).getByRole('textbox', { name: 'Terminal input' })).toBeVisible()
  await expect(focusedPanel(ui)).toHaveAccessibleName('Second item, idle')
  await expect(item.locator('[data-sample-session-result]')).toHaveText('Started.')
  await destination(ui, 'Sessions').click()
  await expect(sessionRow(ui, 'Second item', 'idle')).toBeVisible()
  // Read by the CLI as its opening prompt, not as one more `--mcp-config` file,
  // and the tools still load beside it.
  const run = await claudeRunIn(world, world.projects.alpha)
  expect(run.argv[run.argv.indexOf('-n') + 1]).toBe('Second item')
  expect(run.argv).toContain('--mcp-config')
  expect(run.openingPrompt).toBe('work on Second item')
  expect(Object.keys(run.mcpServers)).toEqual(expect.arrayContaining(['floti-browser', 'floti-sessions', 'floti-plugin-sample']))
  expect(run.exitCode).toBeNull()
  // The host runs it, in that folder.
  const sessions = await ui.evaluate(() => (window as unknown as FlotiWindow).__flotiRouted.invoke('session:list'))
  expect(sessions).toEqual([expect.objectContaining({ name: 'Second item', projectPath: world.projects.alpha })])
})

test('a plugin page opens a link as a web page from a click, held to the reach a typed address meets', async ({
  desktop,
  sample
}) => {
  const fixture = await startBrowserFixture()
  try {
    const ui = desktop.window
    await storeToken(ui, sample.server.url)
    const panel = await openPanel(ui)
    // A double click, so the item's panel stays when the link opens.
    await panel.locator('[data-sample-item="2"]').dblclick()
    const item = await pluginFrame(ui, 'dist/tabs/item.html')
    const address = ui.getByRole('combobox', { name: 'Address' })

    // Without a click, nothing opens.
    await activationLapsed(desktop)
    const unasked = await inDesktop<string>(
      desktop,
      `floti.open(${JSON.stringify(`${fixture.httpsLoopback}/two`)}).then(() => 'opened', (error) => error.code)`,
      item.url()
    )
    expect(unasked).toBe('not-allowed')
    await expect(address).toHaveCount(0)

    // Only https.
    await item.locator('[data-sample-link-address]').fill(`${fixture.http}/two`)
    await item.locator('[data-sample-link-open]').click()
    await expect(item.locator('[data-sample-link-error]')).toHaveText('invalid: open takes https addresses only, not http:')
    await expect(address).toHaveCount(0)

    // From a click, beside the item, with the keyboard.
    await item.locator('[data-sample-link-address]').fill(`${fixture.httpsLoopback}/two`)
    await item.locator('[data-sample-link-open]').click()
    await expectPanels(ui, ['Second item', 'Floti fixture two'])
    await expect(focusedPanel(ui)).toHaveAccessibleName('Floti fixture two')
    // Main had taken the link by now, so it took it before this.
    const opened = await desktop.app.evaluate(() => Date.now())
    await expect(address).toHaveValue(`${fixture.httpsLoopback}/two`)
    await expect(item.locator('[data-sample-link-error]')).toHaveCount(0)

    // "Localhost only" refuses it in the page's own panel, as it would a typed address.
    await ui.evaluate(() => (window as unknown as FlotiWindow).__flotiRouted.invoke('settings:write', { browserReach: 'local' }))
    await handleOf(panelNamed(ui, 'Second item')).click()
    await item.locator('[data-sample-link-address]').fill(`${fixture.httpsNamed}/two`)
    // One link a second per plugin (`LINK_SPACING_MS`; host.test.ts steps it),
    // read on the clock main measures it by.
    await expect.poll(() => desktop.app.evaluate(() => Date.now())).toBeGreaterThanOrEqual(opened + 1000)
    await item.locator('[data-sample-link-open]').click()
    await expect(ui.getByRole('status').filter({ hasText: 'Localhost only' })).toHaveText(
      'Allowed sites is set to “Localhost only”. Change it in Settings › Browser.'
    )
    // It took the place of the page before it, which nobody kept.
    await expect(address).toHaveValue(`${fixture.httpsNamed}/two`)
    await expect(panels(ui)).toHaveCount(2)
    expect(fixture.requests.filter((request) => request.startsWith(fixture.httpsNamed))).toEqual([])
  } finally {
    await fixture.close()
  }
})
