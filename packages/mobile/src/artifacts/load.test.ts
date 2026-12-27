import { expect, it } from 'vitest'
import { Cell } from '../runtime/store'
import { UNREACHABLE, WELCOME } from '../runtime/testkit'
import { type HostState, RequestFailed } from '../runtime/types'
import type { KeptVersion } from './files'
import { PageLoad } from './load'

const online = (): HostState => ({ state: 'online', welcome: WELCOME })
const AWAY: HostState = { state: 'offline', problem: UNREACHABLE, retries: true }
const file = { sha256: 'a', bytes: 1, contentType: null }
const VERSION: KeptVersion = { entry: 'index.html', headers: {}, files: { 'index.html': file, 'page.css': file } }

function load() {
  const state = new Cell<HostState>(online())
  const status: Record<string, number> = {}
  const open = { fails: false }
  const pages = {
    open: async () => {
      if (open.fails) throw new RequestFailed('offline', null, 'the host is not connected')
      return VERSION
    },
    read: async (_artifact: string, _version: number, asked: string) => ({
      status: status[asked] ?? 200,
      contentType: 'text/x',
      body: new Uint8Array(0)
    })
  }
  return { state, status, open, page: new PageLoad({ state }, pages, 'art', 1) }
}

it('is whole when all it lists came, whatever else its page asks for', async () => {
  const { state, status, page } = load()
  status['/favicon.ico'] = 404
  await page.open()
  for (const asked of ['/index.html', '/page.css', '/favicon.ico']) await page.read(asked)
  expect(page.missing.get()).toBeNull()
  state.set(AWAY)
  state.set(online())
  expect(page.isDue(state.get())).toBe(false)
})

it('is not whole once a file did not come, and is due again when its host is back', async () => {
  const { state, status, page } = load()
  await page.open()
  await page.read('/index.html')
  status['/page.css'] = 503
  await page.read('/page.css')
  expect(page.missing.get()).not.toBeNull()
  // On the connection it failed on, it would only fail again.
  expect(page.isDue(state.get())).toBe(false)
  state.set(AWAY)
  expect(page.isDue(state.get())).toBe(false)
  state.set(online())
  expect(page.isDue(state.get())).toBe(true)
})

it('is due at once when its host was back before the file was given up', async () => {
  const { state, status, page } = load()
  await page.open()
  status['/page.css'] = 503
  const reading = page.read('/page.css')
  state.set(AWAY)
  state.set(online())
  await reading
  expect(page.isDue(state.get())).toBe(true)
})

it('is due again too where the version itself could not be asked for', async () => {
  const { state, open, page } = load()
  state.set(AWAY)
  open.fails = true
  await expect(page.open()).rejects.toThrow()
  state.set(online())
  expect(page.isDue(state.get())).toBe(true)
})
