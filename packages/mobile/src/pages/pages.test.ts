import { expect, test } from 'vitest'
import type { SessionRecord } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Hosts } from '../runtime/hosts'
import { HOST, KNOWN, live, record, settle, START, UNREACHABLE, World } from '../runtime/testkit'
import { localLink, NotOpened, type OpenPort, Pages } from './pages'

/** A connected host with `records` running, and the pages opened of it. */
async function start(records: SessionRecord[]) {
  const world = new World()
  world.book.set(HOST.id, { host: HOST, known: KNOWN })
  const hosts = await Hosts.open(world.ports, world.phone)
  const host = hosts.get(HOST.id)
  if (!host) throw new Error('no host was opened')
  await world.link.succeed()
  await say(world, records)
  const asked: { sessions: readonly number[]; port: number }[] = []
  const shown: string[] = []
  const closed: number[] = []
  let answer = async (): Promise<Omit<OpenPort, 'close'>> => ({ session: 1, local: 5173 })
  let show = async () => {}
  const pages = new Pages(hosts, {
    open: async (_host, sessions, port) => {
      asked.push({ sessions, port })
      const opened = await answer()
      return { ...opened, close: () => closed.push(opened.local) }
    },
    show: async (address) => {
      await show()
      shown.push(address)
    }
  })
  const tap = (url: string, sessionId: number | null = 1, signal = new AbortController().signal) => {
    const link = localLink(url)
    if (!link) throw new Error('not a local link')
    return pages.open(host, sessionId, link, '#000000', signal)
  }
  return {
    world, hosts, host, pages, asked, shown, closed, tap,
    answers: (next: typeof answer) => (answer = next),
    shows: (next: typeof show) => (show = next)
  }
}

async function say(world: World, records: SessionRecord[]) {
  world.link.subscriber('session:activity').snapshot([])
  world.link.subscriber('sessions:overview').snapshot({ sessions: records.map(({ id }) => live(id, 'idle', START)), readAtMs: START })
  await world.link.list(records)
}

/** Ends the connection, and waits until another is being made. */
async function loseAndDial(world: World) {
  const made = world.links.length
  await world.link.lose()
  await world.clock.step(10_000)
  expect(world.links.length).toBeGreaterThan(made)
}

test.each([
  ['http://localhost:5173/a%20b/?q=1&r=2#top', 5173, 'http://localhost:9/a%20b/?q=1&r=2#top'],
  ['http://127.0.0.1:8080', 8080, 'http://127.0.0.1:9/'],
  ['http://0.0.0.0:3000/x', 3000, 'http://localhost:9/x'],
  ['http://[::1]:3000/x', 3000, 'http://localhost:9/x'],
  ['http://[::]:3000/x', 3000, 'http://localhost:9/x'],
  ['http://localhost/x', 80, 'http://localhost:9/x'],
  ['https://LOCALHOST/x', 443, 'https://localhost:9/x']
])('%s is a server’s on the computer', (url, port, at) => {
  const link = localLink(url)
  expect(link?.port).toBe(port)
  expect(link?.at(9)).toBe(at)
})

test.each(['https://example.com:5173', 'http://192.168.1.4:5173', 'http://localhost.example.com', 'ftp://localhost', 'localhost:5173', ''])(
  '%s is not',
  (url) => expect(localLink(url)).toBeNull()
)

test('the session a link is in is looked at first, then its family, then the others', async () => {
  const { tap, asked, shown } = await start([record(1), record(2), record(3, { parentId: 2 }), record(4, { parentId: 2 })])
  expect(await tap('http://localhost:5173/a?b', 3)).toBeNull()
  expect(await tap('http://localhost:5173/', null)).toBeNull()
  expect(asked.map(({ sessions }) => sessions)).toEqual([
    [3, 2, 4, 1],
    [1, 2, 3, 4]
  ])
  expect(shown).toEqual(['http://localhost:5173/a?b', 'http://localhost:5173/'])
})

test('one port is open at a time, until the page is left', async () => {
  const { tap, pages, closed, shown, answers } = await start([record(1)])
  answers(async () => ({ session: 1, local: 40001 }))
  await tap('http://localhost:5173/a')
  expect(shown).toEqual(['http://localhost:40001/a'])
  answers(async () => ({ session: 1, local: 40002 }))
  await tap('http://localhost:5174')
  expect(closed).toEqual([40001])
  pages.close()
  pages.close()
  expect(closed).toEqual([40001, 40002])
})

test('its port closes when its session has ended, and not while the host is away', async () => {
  const { tap, closed, world, answers } = await start([record(1), record(2, { parentId: 1 })])
  answers(async () => ({ session: 2, local: 5173 }))
  await tap('http://localhost:5173')
  await loseAndDial(world)
  expect(closed).toEqual([])
  await world.link.succeed()
  await say(world, [record(1)])
  expect(closed).toEqual([5173])
})

test('its port closes when the host is removed', async () => {
  const { tap, closed, hosts } = await start([record(1)])
  await tap('http://localhost:5173')
  await hosts.remove(HOST.id)
  expect(closed).toEqual([5173])
})

test('each reason a page does not open is one line', async () => {
  const { tap, closed, shown, answers, shows, world } = await start([record(1)])
  const refuse = (kind: NotOpened['kind']) => answers(() => Promise.reject(new NotOpened(kind)))
  refuse('notListening')
  expect(await tap('http://localhost:5173')).toBe('No session serves port 5173')
  refuse('offline')
  expect(await tap('http://localhost:5173')).toBe('studio isn’t connected')
  refuse('noFreePort')
  expect(await tap('http://localhost:5173')).toBe('Couldn’t open the page')
  answers(async () => ({ session: 1, local: 5173 }))
  shows(() => Promise.reject(new Error('no browser')))
  expect(await tap('http://localhost:5173')).toBe('Couldn’t open the page')
  expect(closed).toEqual([5173])
  await loseAndDial(world)
  expect(await tap('http://localhost:5173')).toBe('studio isn’t connected')
  await world.link.fail(UNREACHABLE)
  expect(await tap('http://localhost:5173')).toBe('studio didn’t answer')
  expect(shown).toEqual([])
})

test('a host too old says so', async () => {
  const { tap, world } = await start([record(1)])
  await loseAndDial(world)
  await world.link.fail({ kind: 'versionMismatch', update: 'host' })
  expect(await tap('http://localhost:5173')).toBe('Floti on studio needs an update')
})

test('a page that is wanted no more is not shown, and its port closes', async () => {
  const { tap, closed, shown, answers } = await start([record(1)])
  const opening = Promise.withResolvers<{ session: number; local: number }>()
  answers(() => opening.promise)
  const wanted = new AbortController()
  const tapped = tap('http://localhost:5173', 1, wanted.signal)
  await settle()
  wanted.abort()
  opening.resolve({ session: 1, local: 5173 })
  expect(await tapped).toBeNull()
  expect(shown).toEqual([])
  expect(closed).toEqual([5173])
})
