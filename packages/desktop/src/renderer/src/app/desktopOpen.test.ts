import { LOCAL_HOST_KEY } from '@floti/core/types'
import { SETTINGS_SECTIONS, settingsSectionNamed } from '@floti/ui'
import { describe, expect, it } from 'vitest'
import desktopTable from '../../../../../../crates/host/src/server/desktop_tools.json'
import { openForAgent, type DesktopOpenWindow } from './desktopOpen'

const ROOT = 'C:\\work\\my project'
const FILE = 'C:\\work\\my project\\src\\main.rs'

/** A window that records what it was asked to do. */
function windowWith(isOnShow = true) {
  const done: unknown[][] = []
  const window: DesktopOpenWindow = {
    openBeside: (ref, host, session) => done.push(['openBeside', ref, host, session]),
    show: (view, host, session) => done.push(['show', view, host, session]),
    isOnShow: () => isOnShow
  }
  return { window, done }
}

const call = (args: unknown, host = LOCAL_HOST_KEY) => ({ host, session: 7, tool: 'desktop_open', arguments: args })

const texts = (result: { content: { text: string }[] }): string[] => result.content.map((block) => block.text)

describe('desktop_open in the window', () => {
  it('opens a file beside the caller at its line, and says so in words and as JSON', async () => {
    const { window, done } = windowWith()
    const result = await openForAgent(call({ view: 'file', root: ROOT, path: FILE, line: 42 }), window)
    expect(done).toEqual([
      ['show', { view: 'line', host: LOCAL_HOST_KEY, path: FILE, line: 42 }, LOCAL_HOST_KEY, 7],
      ['openBeside', { kind: 'file', root: ROOT, path: FILE }, LOCAL_HOST_KEY, 7]
    ])
    expect(result.isError).toBeUndefined()
    const [sentence, json] = texts(result)
    expect(sentence).toBe('Opened main.rs beside your session, at line 42.')
    expect(JSON.parse(json!)).toEqual({ opened: 'file', path: FILE, line: 42 })
  })

  it('opens a file on what the caller changed in it', async () => {
    const { window, done } = windowWith()
    const result = await openForAgent(call({ view: 'file', root: ROOT, path: FILE, changes: true }), window)
    expect(done).toEqual([
      ['openBeside', { kind: 'file', root: ROOT, path: FILE }, LOCAL_HOST_KEY, 7],
      ['show', { view: 'changes', host: LOCAL_HOST_KEY, path: FILE, session: 7 }, LOCAL_HOST_KEY, 7]
    ])
    const [sentence, json] = texts(result)
    expect(sentence).toBe('Opened what your session and those below it changed in main.rs beside your session.')
    expect(JSON.parse(json!)).toEqual({ opened: 'file', path: FILE, changes: true })
  })

  it('opens a remote host’s file on that host', async () => {
    const { window, done } = windowWith()
    const result = await openForAgent(call({ view: 'file', root: '/srv/app', path: '/srv/app/a.ts' }, 'build-box'), window)
    expect(done).toContainEqual(['openBeside', { kind: 'file', root: '/srv/app', path: '/srv/app/a.ts', host: 'build-box' }, 'build-box', 7])
    expect(done.some(([what]) => what === 'show')).toBe(false)
    expect(texts(result)[0]).toBe('Opened a.ts beside your session.')
  })

  it('opens Files on a folder beside the caller, opens a project’s page beside the caller, and offers History with the search', async () => {
    const { window, done } = windowWith()
    const folder = await openForAgent(call({ view: 'folder', root: ROOT, path: `${ROOT}\\src` }), window)
    expect(done).toContainEqual(['show', { view: 'folder', host: LOCAL_HOST_KEY, root: ROOT, path: `${ROOT}\\src` }, LOCAL_HOST_KEY, 7])
    expect(done).toContainEqual(['openBeside', { kind: 'files', root: ROOT }, LOCAL_HOST_KEY, 7])
    expect(texts(folder)[0]).toBe(`Opened src in Files beside your session, on ${ROOT}, with its changed files marked.`)

    const page = await openForAgent(call({ view: 'project', path: ROOT }), window)
    expect(done).toContainEqual(['openBeside', { kind: 'project', path: ROOT }, LOCAL_HOST_KEY, 7])
    expect(texts(page)[0]).toBe('Opened the page of my project beside your session.')

    const history = await openForAgent(call({ view: 'history', search: 'login bug' }, 'build-box'), window)
    expect(done).toContainEqual(['show', { view: 'history', host: 'build-box', session: 7, search: 'login bug' }, 'build-box', 7])
    expect(texts(history)[0]).toBe('Gave the user a notice whose Show opens History, searching for “login bug”.')

    const past = await openForAgent(call({ view: 'history', search: '', conversation: 'c-1' }), window)
    expect(done.at(-1)).toEqual(['show', { view: 'history', host: 'local', session: 7, search: '', conversation: 'c-1' }, 'local', 7])
    expect(texts(past).join(' ')).not.toContain('c-1')
  })

  it('opens an artifact beside the session that published it, on its newest version', async () => {
    const { window, done } = windowWith()
    const ref = { kind: 'artifact', artifact: 'ab12', host: 'build-box' }
    const opened = await openForAgent(call({ view: 'artifact', id: 'ab12', version: 3 }, 'build-box'), window)
    expect(done).toEqual([
      ['show', { view: 'newest', ref }, 'build-box', 7],
      ['openBeside', ref, 'build-box', 7]
    ])
    expect(texts(opened)[0]).toBe('Opened version 3 of the artifact beside your session.')
    expect(JSON.parse(texts(opened)[1]!)).toEqual({ opened: 'artifact', id: 'ab12', version: 3 })
  })

  it('opens a plugin\u2019s page beside the session it is linked in', async () => {
    const { window, done } = windowWith()
    const page = { plugin: 'ledger', tab: 'entry', params: { id: 1 }, title: 'L-1 Rent' }
    const opened = await openForAgent(call({ view: 'plugin', ...page }, 'build-box'), window)
    expect(done).toEqual([['openBeside', { kind: 'plugin', ...page, host: 'build-box' }, 'build-box', 7]])
    expect(texts(opened)[0]).toBe('Opened L-1 Rent beside your session.')
    expect(await openForAgent(call({ view: 'plugin', ...page, params: { id: [] } }), window)).toMatchObject({ isError: true })
  })

  it('opens Settings on a section, or where it was left', async () => {
    const { window, done } = windowWith()
    const agents = await openForAgent(call({ view: 'settings', section: 'agents' }), window)
    expect(done).toContainEqual(['show', { view: 'section', section: 'agents' }, LOCAL_HOST_KEY, 7])
    expect(done).toContainEqual(['openBeside', { kind: 'settings' }, LOCAL_HOST_KEY, 7])
    expect(texts(agents)[0]).toBe('Opened Settings on Agents beside your session.')

    const plain = windowWith()
    const left = await openForAgent(call({ view: 'settings' }), plain.window)
    expect(plain.done.some(([what]) => what === 'show')).toBe(false)
    expect(texts(left)[0]).toBe('Opened Settings beside your session.')
  })

  it('tells a caller that is not on show that the user sees it later', async () => {
    const { window } = windowWith(false)
    const result = await openForAgent(call({ view: 'settings' }), window)
    expect(texts(result)[0]).toBe('Opened Settings beside your session. Your session is not on show, so the user sees it when they go to it.')
  })

  it('opens nothing for what it cannot read', async () => {
    for (const args of [null, 'file', { view: 'window' }, { view: 'file', path: FILE }, { view: 'settings', section: 'secret' }]) {
      const { window, done } = windowWith()
      const result = await openForAgent(call(args), window)
      expect(result.isError).toBe(true)
      expect(done).toEqual([])
    }
  })

  it('offers every Settings page by its name now and before, and each opens one', () => {
    const tool = desktopTable.tools.find((each) => each.name === 'desktop_open')
    const offered = (tool?.inputSchema.properties.section as { enum: string[] }).enum
    expect(offered.slice(0, SETTINGS_SECTIONS.length)).toEqual(SETTINGS_SECTIONS.map((section) => section.id))
    const opens = offered.slice(SETTINGS_SECTIONS.length).map((id) => [id, settingsSectionNamed(id)])
    expect(opens).toEqual([
      ['general', 'keyboard'],
      ['files', 'browser'],
      ['hosts', 'computers'],
      ['devices', 'computers'],
      ['tools', 'permissions']
    ])
  })
})
