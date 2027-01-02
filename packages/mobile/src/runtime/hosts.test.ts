import { expect, test } from 'vitest'
import type { PushRegistration, RouteState, SessionPrompt, SessionRecord, Welcome } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Hosts } from './hosts'
import { calledOf } from '../hosts/home'
import { CODE, type FakeLink, HOST, KNOWN, KNOWN_BY_CODE, live, LOST, record, settle, START, UNREACHABLE, World } from './testkit'
import { type HostSessions, RequestFailed } from './types'

async function open(world: World) {
  const hosts = await Hosts.open(world.ports, world.phone)
  const host = hosts.hosts.get()[0]
  if (!host) throw new Error('no host was opened')
  return { hosts, host }
}

/** Has the host say what runs on it. */
async function say(link: FakeLink, records: SessionRecord[], waiting?: { id: number; waitingFor: string; prompt?: SessionPrompt }) {
  link.subscriber('session:activity').snapshot(
    records.map(({ id }) => ({
      id,
      activity: id === waiting?.id ? 'waiting' : 'busy',
      waitingFor: id === waiting?.id ? waiting.waitingFor : null,
      message: null,
      ...(id === waiting?.id && waiting.prompt && { prompt: waiting.prompt })
    }))
  )
  link.subscriber('sessions:overview').snapshot({
    sessions: records.map(({ id }) => live(id, id === waiting?.id ? 'waiting' : 'busy', START - 5_000)),
    readAtMs: START
  })
  await link.list(records)
  await sayEnded(link, [])
}

/** Has the host say how sessions that are gone ended, if it was asked. */
async function sayEnded(link: FakeLink, endings: unknown[]) {
  const at = link.asked.findIndex(({ channel }) => channel === 'session:endings')
  link.asked.splice(at, at < 0 ? 0 : 1)[0]?.answer(endings)
  await settle()
}

const saved = (world: World) => world.book.set(HOST.id, { host: HOST, known: KNOWN })

test('a host opens with the sessions it last had, and then with those it has', async () => {
  const world = new World()
  saved(world)
  const last: HostSessions = { list: [], asOf: START - 60_000 }
  world.cache.set(HOST.id, last)
  const { host } = await open(world)
  expect(host.sessions.get()).toBe(last)
  expect(world.link.known).toEqual(KNOWN)
  await world.link.succeed()
  await say(world.link, [record(2, { parentId: 1 }), record(3), record(1, { label: 'checkout', title: 'Paging' })], {
    id: 3,
    waitingFor: 'Run the migration?'
  })
  const { list } = host.sessions.get()
  expect(list.map(({ id, name, state }) => [id, name, state])).toEqual([
    [1, 'checkout', 'working'],
    [2, 'session 2', 'working'],
    [3, 'session 3', 'waiting']
  ])
  expect(list[2]).toMatchObject({ detail: 'Run the migration?', since: START - 5_000 })
})

test('a list asked for while one is on its way is asked for once more', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  const { link } = world
  link.subscriber('session:exit').event(record(1))
  link.subscriber('session:exit').event(record(2))
  expect(link.asked).toHaveLength(1)
  await say(link, [record(1), record(2), record(3)])
  expect(link.asked).toHaveLength(1)
  await link.list([record(3)])
  expect(link.asked).toHaveLength(0)
  expect(host.sessions.get().list.map(({ id }) => id)).toEqual([3])
})

test('a host that goes away keeps its sessions as they were, without what one waits on on disk', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  const prompt: SessionPrompt = { id: 'p', action: 'run', tool: 'Bash', text: 'drop table', answers: ['deny'] }
  await say(world.link, [record(1)], { id: 1, waitingFor: 'Delete the table?', prompt })
  await world.clock.step(60_000)
  await world.link.lose(LOST)
  expect(host.sessions.get()).toMatchObject({ asOf: START + 60_000, list: [{ id: 1, state: 'waiting', prompt }] })
  expect(world.cache.get(HOST.id)).toMatchObject({ list: [{ id: 1, detail: null }] })
  expect(JSON.stringify(world.cache.get(HOST.id))).not.toContain('drop table')
  // The next connection's list waits for all of what the host says.
  await world.link.succeed()
  await world.link.list([])
  expect(host.sessions.get().list).toHaveLength(1)
})

test('after a restart, the last sessions are not current until this connection has listed them', async () => {
  const world = new World()
  saved(world)
  const last: HostSessions = { list: [], asOf: START - 60_000 }
  world.cache.set(HOST.id, last)
  const { host } = await open(world)
  await world.link.succeed()
  expect(host.state.get().state).toBe('online')
  expect(host.sessions.get()).toBe(last)
  await say(world.link, [record(1)])
  expect(host.sessions.get()).toMatchObject({ current: true, asOf: START, list: [{ id: 1 }] })
  expect(world.cache.get(HOST.id)).not.toHaveProperty('current')
})

test('after a reconnect, sessions are as last known until the new connection has listed them', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  await say(world.link, [record(1)])
  await world.clock.step(60_000)
  await world.link.lose()
  await world.link.succeed()
  expect(host.state.get().state).toBe('online')
  expect(host.sessions.get()).toMatchObject({ current: false, asOf: START + 60_000, list: [{ id: 1 }] })
  await say(world.link, [record(2)])
  expect(host.sessions.get()).toMatchObject({ current: true, list: [{ id: 2 }] })
})

test('a session whose turn is over waits while its background task or one it started goes on, and is idle after', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  await say(world.link, [record(1), record(2), { ...record(3), parentId: 1 }])
  const at = (id: number, activity: 'busy' | 'shell' | 'idle') => ({ id, activity, waitingFor: null, message: null })
  world.link.subscriber('session:activity').snapshot([at(1, 'idle'), at(2, 'shell'), at(3, 'busy')])
  await settle()
  const states = () => host.sessions.get().list.map(({ id, state }) => [id, state])
  expect(states()).toEqual([[1, 'pending'], [3, 'working'], [2, 'pending']])
  world.link.subscriber('session:activity').snapshot([at(1, 'idle'), at(2, 'idle'), at(3, 'idle')])
  await settle()
  expect(states()).toEqual([[1, 'idle'], [3, 'idle'], [2, 'idle']])
})

test('a list that is refused leaves the sessions as last known, and is asked for again', async () => {
  const world = new World()
  saved(world)
  const last: HostSessions = { list: [], asOf: START - 60_000 }
  world.cache.set(HOST.id, last)
  const { host } = await open(world)
  await world.link.succeed()
  const { link } = world
  link.subscriber('session:activity').snapshot([{ id: 1, activity: 'busy', waitingFor: null, message: null }])
  link.subscriber('sessions:overview').snapshot({ sessions: [], readAtMs: START })
  // It was wanted again meanwhile, which waits with the rest.
  await link.refuseList()
  expect(host.sessions.get()).toBe(last)
  await world.clock.step(999)
  expect(link.asked).toHaveLength(0)
  await world.clock.step(1)
  await link.refuseList()
  await world.clock.step(2_000)
  await link.list([record(1)])
  expect(host.sessions.get()).toMatchObject({ current: true, list: [{ id: 1 }] })
  // One that fails later: what is shown may have ended since.
  link.subscriber('session:exit').missed()
  await link.refuseList()
  expect(host.sessions.get()).toMatchObject({ current: false, list: [{ id: 1 }] })
  await world.clock.step(1_000)
  await link.list([])
  await sayEnded(link, [])
  expect(host.sessions.get()).toMatchObject({ current: true, list: [] })
})

test('a connection found dead on resume leaves the sessions as they were when the app went behind', async () => {
  const world = new World()
  saved(world)
  const { hosts, host } = await open(world)
  await world.link.succeed()
  await say(world.link, [record(1)])
  hosts.phoneChanged({ ...world.phone, inFront: false })
  await world.clock.step(3_600_000)
  hosts.phoneChanged(world.phone)
  // Another is on its way beside it already.
  await world.links[0]?.lose()
  expect(host.sessions.get()).toMatchObject({ current: false, asOf: START })
})

test('a channel refused on one connection is followed again on the next', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  world.link.subscriber('session:activity').ended('it threw')
  world.link.subscriber('sessions:overview').ended('it threw')
  await world.clock.step(60_000)
  await world.link.lose()
  await world.link.succeed()
  await say(world.link, [record(1)])
  expect(host.sessions.get()).toMatchObject({ current: true, list: [{ id: 1, state: 'working' }] })
})

test('a stopped child its parent keeps is not among the running sessions', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  await say(world.link, [record(1), record(2, { parentId: 1, outlive: true }), record(3, { parentId: 1, kept: true })])
  expect(host.sessions.get().list).toMatchObject([
    { id: 1, outlives: false },
    { id: 2, outlives: true }
  ])
})

test('a session renamed here has its new name at once, and its own title back for an empty one', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  const titled = { title: 'Paging' }
  await say(world.link, [record(1, titled), record(2, { ...titled, parentId: 1 })])
  const called = () => host.sessions.get().list.map(calledOf)
  expect(called()).toEqual(['Paging', 'session 2'])
  for (const [typed, label, shown] of [
    [' checkout ', 'checkout', 'checkout'],
    ['  ', null, 'Paging']
  ] as const) {
    const renaming = host.rename(1, typed)
    const asked = world.link.asked.shift()
    expect(asked).toMatchObject({ channel: 'session:rename', payload: { id: 1, label } })
    asked?.answer(record(1, { ...titled, label }))
    await renaming
    expect(called()).toEqual([shown, 'session 2'])
    await world.link.list([record(1, { ...titled, label }), record(2, { ...titled, parentId: 1 })])
  }
  // A refusal reaches who asked, and changes nothing.
  const refused = host.rename(1, 'checkout')
  world.link.asked.shift()?.fail(new RequestFailed('refused', 'internal', 'it is gone'))
  await expect(refused).rejects.toThrow('it is gone')
  expect(called()).toEqual(['Paging', 'session 2'])
})

test('how much of a session is told shows at once where it was chosen, and at the next list where it was not', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  const every = { level: 'every', isDefault: true, defaultLevel: 'every' } as const
  const chosen = { level: 'needsMe', isDefault: false, defaultLevel: 'every' } as const
  await say(world.link, [record(1, { notify: every }), record(2)])
  const told = () => host.sessions.get().list.map(({ notify }) => notify)
  expect(told()).toEqual([every, undefined])
  const choosing = host.setNotify(1, 'needsMe')
  const asked = world.link.asked.shift()
  expect(asked).toMatchObject({ channel: 'session:setNotify', payload: { session: 1, level: 'needsMe' } })
  asked?.answer(record(1, { notify: chosen }))
  await choosing
  expect(told()).toEqual([chosen, undefined])
  await world.link.list([record(1, { notify: every }), record(2)])
  expect(told()).toEqual([every, undefined])
})

test('a connection says how long each step took once its sessions are listed', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  await world.clock.step(300)
  expect(host.tried.get()).toBeNull()
  world.link.bytes = 21_400
  await say(world.link, [record(1)])
  expect(host.tried.get()).toMatchObject({ connected: true, times: { tcp: 800, list: 300 } })
  expect(world.noted).toEqual([
    'Connected in 1.6 s: name lookup 0.0, TCP 0.8, key exchange 0.1, sign-in 0.2, Floti 0.1, welcome 0.1, session list 0.3, 21 KB'
  ])
  await world.clock.step(60_000)
  expect(world.links).toHaveLength(1)
})

test('a try that failed says the step it was in', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  world.link.times = { lookup: 0, tcp: 30_000 }
  await world.link.fail(UNREACHABLE)
  expect(host.tried.get()).toEqual({ connected: false, times: { lookup: 0, tcp: 30_000 } })
  expect(world.noted).toEqual(['Failed at TCP after 30.0 s: name lookup 0.0, TCP 30.0'])
})

test('a connection whose path died before the first list is made again within 10 s', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  // One answer is not all of them.
  world.link.subscriber('session:activity').snapshot([])
  await world.clock.step(9_999)
  expect(world.links[0]?.closed).toBe(true)
  expect(world.links).toHaveLength(2)
  expect(host.tried.get()).toMatchObject({ connected: false, times: { list: 9_000 } })
})

test('a way too slow for the first limit has twice as long each time, then all it needs', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  await world.clock.step(9_000)
  // This list takes 15 s.
  await world.link.succeed()
  await world.clock.step(15_000)
  await say(world.link, [record(1)])
  expect(world.links).toHaveLength(2)
  expect(host.sessions.get()).toMatchObject({ current: true, list: [{ id: 1 }] })

  // Once one has answered it starts over, and the fourth in a row is not cut.
  await world.link.lose()
  for (const limit of [9_000, 18_000, 36_000]) {
    const { link } = world
    await link.succeed()
    await world.clock.step(limit - 1)
    expect(link.closed).toBe(false)
    await world.clock.step(1)
    expect(link.closed).toBe(true)
    // The wait before the next one.
    await world.clock.step(30_000)
  }
  await world.link.succeed()
  await world.clock.step(600_000)
  expect(world.link.closed).toBe(false)
})

test('a connection by which something still comes is kept however long its list takes, and one gone silent is not', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  const { link } = world
  let last = world.clock.now()
  link.quietFor = () => world.clock.now() - last
  for (let took = 0; took < 60_000; took += 8_000) {
    await world.clock.step(8_000)
    last = world.clock.now()
  }
  expect(link.closed).toBe(false)
  await world.clock.step(8_999)
  expect(link.closed).toBe(false)
  await world.clock.step(1)
  expect(link.closed).toBe(true)
  expect(host.tried.get()).toMatchObject({ connected: false })
})

test('on a return the chat on show is asked for beside the list, and a session that is gone ends by the list as ever', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  await say(world.link, [record(1), record(2)])
  host.show(1)
  const told: unknown[] = []
  host.subscribe('session:conversation', { hostSessionId: 1 }, {
    snapshot: () => told.push('snapshot'),
    event: () => {},
    refused: () => told.push('refused')
  })
  await world.link.lose()
  await world.clock.step(1_000)
  const back = world.link
  back.crashed = [record(1, CRASH)]
  await back.succeed()
  const chats = () => back.followed.filter(({ channel }) => channel === 'session:conversation')
  expect(back.asked.map(({ channel }) => channel)).toEqual(['session:list'])
  expect(chats()).toHaveLength(1)
  chats()[0]?.subscriber.ended('There is no session 1.')
  expect(host.sessions.get()).toMatchObject({ current: false, list: [{ id: 1 }, { id: 2 }] })
  await say(back, [record(2)])
  expect(host.sessions.get()).toMatchObject({ current: true, list: [{ id: 2 }], crashed: [{ id: 1 }] })
  expect(chats()).toHaveLength(1)
  expect(told).toEqual(['refused'])
})

test('the list is asked for before anything else and once, and again with each activity after the first, one at a time', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  host.subscribe('plugins:changed', null, { event: () => {} })
  host.subscribe('session:conversation', { hostSessionId: 1 }, { event: () => {} })
  await world.link.succeed()
  const { link } = world
  expect(link.asked.map(({ channel }) => channel)).toEqual(['session:list'])
  expect(link.followed.map(({ channel }) => channel)).toEqual(['session:activity', 'sessions:overview', 'session:exit'])
  await say(link, [record(1)])
  expect(link.asked).toEqual([])
  expect(link.followed.map(({ channel }) => channel)).toContain('session:conversation')
  const tell = (more: object) => {
    link.subscriber('session:activity').event([{ id: 1, activity: 'busy', waitingFor: null, message: null, ...more }])
    link.subscriber('sessions:overview').event({ sessions: [live(1, 'busy', START)], readAtMs: START })
  }
  // The same again says that a title changed.
  tell({})
  tell({})
  tell({ activity: 'idle' })
  expect(link.asked.map(({ channel }) => channel)).toEqual(['session:list'])
  await link.list([record(1)])
  expect(link.asked.map(({ channel }) => channel)).toEqual(['session:list'])
  await link.list([record(1, { title: 'Paging' })])
  expect(link.asked).toEqual([])
  expect(host.sessions.get().list[0]?.title).toBe('Paging')
})

test('a session that began while the first list was on its way is asked for', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  const { link } = world
  link.subscriber('session:activity').snapshot([1, 2].map((id) => ({ id, activity: 'busy', waitingFor: null, message: null })))
  link.subscriber('sessions:overview').snapshot({ sessions: [], readAtMs: START })
  await link.list([record(1)])
  await link.list([record(1), record(2)])
  expect(host.sessions.get().list.map(({ id }) => id)).toEqual([1, 2])
  expect(link.asked).toEqual([])
})

test('the time for the first answers does not run while the app is behind', async () => {
  const world = new World()
  saved(world)
  const { hosts } = await open(world)
  await world.link.succeed()
  const [first] = world.links
  hosts.phoneChanged({ ...world.phone, inFront: false })
  await world.clock.step(600_000)
  hosts.phoneChanged(world.phone)
  first?.probes[0]?.(true)
  await settle()
  await world.clock.step(8_999)
  expect(first?.closed).toBe(false)
  await world.clock.step(1)
  expect(first?.closed).toBe(true)
  // The one begun at once on coming back was given up as the first answered.
  expect(world.links.map(({ closed }) => closed)).toEqual([true, true, false])
})

test('a session renamed on its host has its new name here', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  await say(world.link, [record(1)])
  world.link.subscriber('sessions:overview').event({ sessions: [{ ...live(1, 'busy', START), name: 'checkout' }], readAtMs: START })
  await world.link.list([record(1, { label: 'checkout' })])
  expect(host.sessions.get().list[0]?.name).toBe('checkout')
})

test('a time in a state is by the clock of the phone, whatever the age of what the host read', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  await say(world.link, [record(1)])
  const since = () => host.sessions.get().list[0]?.since
  const overview = (readAtMs: number, sinceMs: number) => ({ sessions: [live(1, 'busy', sinceMs)], readAtMs })
  await world.clock.step(300_000)
  world.link.subscriber('sessions:overview').snapshot(overview(START, START - 5_000))
  expect(since()).toBe(START - 5_000)
  // The host's clock is an hour behind.
  const behind = world.clock.now() - 3_600_000
  world.link.subscriber('sessions:overview').event(overview(behind, behind - 5_000))
  expect(since()).toBe(world.clock.now() - 5_000)
})

test('a request made while the host is away is refused, not kept', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await expect(host.request('session:list', null)).rejects.toMatchObject({ kind: 'offline' })
  await world.link.succeed()
  expect(world.link.asked).toHaveLength(1)
})

test('a host being added is kept once it has connected', async () => {
  const world = new World()
  const hosts = await Hosts.open(world.ports, world.phone)
  const trial = hosts.add('studio', HOST.address)
  expect(hosts.get(trial.runtime.id)).toBe(trial.runtime)
  await world.link.fail(UNREACHABLE)
  expect(hosts.hosts.get()).toEqual([])
  expect(world.book.size).toBe(0)
  trial.runtime.retry()
  await world.link.succeed()
  trial.cancel()
  expect(world.link.closed).toBe(false)
  expect(hosts.hosts.get()).toEqual([trial.runtime])
  expect(world.book.get(trial.runtime.id)?.known).toEqual(KNOWN)
  expect(trial.runtime.facts.get()).toEqual(KNOWN.facts)
})

test('a host leaves what its agents are called for when it is away', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  const backends = [{ id: 'claude-code', name: 'Claude Code' }] as Welcome['backends']
  await world.link.succeed(undefined, backends)
  expect(host.facts.get()?.backends).toEqual(backends)
  expect(world.book.get(host.id)?.known?.facts.backends).toEqual(backends)
})

test('a host given up while it is added leaves nothing', async () => {
  const world = new World()
  const hosts = await Hosts.open(world.ports, world.phone)
  const trial = hosts.add('studio', HOST.address)
  trial.cancel()
  await world.link.succeed()
  expect(world.link.closed).toBe(true)
  expect(hosts.get(trial.runtime.id)).toBeUndefined()
  expect(world.book.size).toBe(0)
})

test('a code adds a second host by its computer’s name, and the first stays as it is', async () => {
  const world = new World()
  saved(world)
  const { hosts, host } = await open(world)
  const [first] = world.links
  await first?.succeed()
  const trial = hosts.addByCode(CODE)
  expect(world.link.host).toEqual({ id: trial.runtime.id, name: 'Computer', door: CODE.door })
  expect(world.link.first.code).toBe(CODE)
  // What did not get an answer is sent again, by the user's hand.
  await world.link.fail(UNREACHABLE)
  trial.runtime.retry()
  expect(world.link.first.code).toBe(CODE)
  await world.link.succeed('Laptop')
  expect(hosts.hosts.get()).toEqual([host, trial.runtime])
  expect(world.book.get(HOST.id)).toEqual({ host: HOST, known: KNOWN })
  expect(first?.closed).toBe(false)
  const kept = world.book.get(trial.runtime.id)
  expect(kept).toMatchObject({ host: { name: 'Laptop', door: CODE.door }, known: { flotiHostKey: CODE.flotiHostKey } })
  expect(JSON.stringify(kept)).not.toContain(CODE.secret)
  expect(hosts.withKey(CODE.flotiHostKey)).toBe(trial.runtime)
  expect(hosts.withKey('00')).toBeUndefined()

  // Once it was let in, its key is enough.
  await hosts.change(trial.runtime.id, 'Mine')
  await world.link.lose()
  await world.clock.step(1_000)
  expect(world.link.first.code).toBeNull()
  expect(world.link.known).toMatchObject({ flotiHostKey: CODE.flotiHostKey })
  await world.link.succeed('Laptop')
  expect(trial.runtime.host.get().name).toBe('Mine')
})

test('a computer that gives no name, or one that is taken, is told from the others', async () => {
  const world = new World()
  const hosts = await Hosts.open(world.ports, world.phone)
  for (const [computer, name] of [
    [undefined, 'Computer'],
    [' ', 'Computer 2'],
    ['Laptop', 'Laptop'],
    ['Laptop', 'Laptop 2']
  ] as const) {
    const { runtime } = hosts.addByCode(CODE)
    await world.link.succeed(computer)
    expect(runtime.host.get().name).toBe(name)
  }
})

const byCode = (world: World) =>
  world.book.set('laptop', { host: { id: 'laptop', name: 'Laptop', door: CODE.door }, known: KNOWN_BY_CODE })

test('a removed phone comes back to the same host with a new code', async () => {
  const world = new World()
  byCode(world)
  const { hosts, host } = await open(world)
  expect(world.link.first.code).toBeNull()
  await world.link.fail({ kind: 'notLetIn' })
  await world.clock.step(600_000)
  expect(world.links).toHaveLength(1)
  const code = { ...CODE, door: { ...CODE.door, relays: ['https://other.example'] }, secret: '77'.repeat(32) }
  hosts.renew('laptop', code)
  expect(world.link.first.code).toBe(code)
  expect(world.link.host.door).toEqual(code.door)
  expect(world.doorsLetGo).toEqual([CODE.door.endpoint])
  await world.link.succeed('Another name')
  expect(hosts.hosts.get()).toEqual([host])
  expect(world.book.get('laptop')?.host).toEqual({ id: 'laptop', name: 'Laptop', door: code.door })
})

test('the way to a host’s own door is kept when the setting goes off, and follows its relays', async () => {
  const world = new World()
  byCode(world)
  await open(world)
  await world.link.succeed()
  await say(world.link, [])
  const sayRoute = (address: RouteState['address']) => {
    world.link.subscriber('route:state').event({ address, joined: address !== null, problem: null })
    return settle()
  }
  const kept = () => world.book.get('laptop')?.host.door
  await sayRoute(null)
  expect(kept()).toEqual(CODE.door)
  await sayRoute({ key: CODE.door.endpoint, secret: 'bb', relays: ['https://other.example'] })
  expect(kept()).toEqual({ endpoint: CODE.door.endpoint, relays: ['https://other.example'] })
  expect(JSON.stringify(world.book.get('laptop'))).not.toContain('"bb"')
  expect(world.doorsLetGo).toEqual([])
  await sayRoute({ key: 'cc'.repeat(32), secret: 'bb', relays: ['https://other.example'] })
  expect(world.doorsLetGo).toEqual([CODE.door.endpoint])
  expect(world.links).toHaveLength(1)
})

test('the way a connection has found is kept as the app goes behind, for the next', async () => {
  const world = new World()
  byCode(world)
  const { hosts } = await open(world)
  await world.link.succeed()
  await say(world.link, [])
  const way = { byRoute: true, direct: ['192.168.1.20:52800'] }
  world.link.goes = way
  hosts.phoneChanged({ inFront: false, network: world.phone.network })
  await settle()
  expect(world.book.get('laptop')?.known?.way).toEqual(way)
  await world.link.lose()
  hosts.phoneChanged({ inFront: true, network: world.phone.network })
  await settle()
  expect(world.links).toHaveLength(2)
  expect(world.link.known?.way).toEqual(way)
  expect(world.logged.join()).not.toContain('192.168')
})

test('a new name keeps the connection and a new address makes another, held to the same keys', async () => {
  const world = new World()
  saved(world)
  const { hosts, host } = await open(world)
  await world.link.succeed()
  await hosts.change(HOST.id, 'attic', HOST.address)
  expect(world.links).toHaveLength(1)
  expect(world.letGo).toEqual([])
  await hosts.change(HOST.id, 'attic', { ...HOST.address, port: 2222 })
  // What it showed may be another computer's.
  expect(world.letGo).toEqual([HOST.id])
  expect(world.links[0]?.closed).toBe(true)
  expect(world.link.host.address?.port).toBe(2222)
  expect(world.link.known).toEqual(KNOWN)
  expect(host.host.get().name).toBe('attic')
  expect(world.book.get(HOST.id)?.host).toEqual(host.host.get())
})

test('a host that could not be removed from storage stays', async () => {
  const world = new World()
  saved(world)
  const { ports } = world
  const remove = ports.book.remove
  let fails = true
  const book = { ...ports.book, remove: (id: string) => (fails ? Promise.reject(new Error('locked')) : remove(id)) }
  const hosts = await Hosts.open({ ...ports, book }, world.phone)
  await expect(hosts.remove(HOST.id)).rejects.toThrow('locked')
  expect(hosts.hosts.get()).toHaveLength(1)
  expect(world.link.closed).toBe(false)
  fails = false
  await hosts.remove(HOST.id)
  expect([hosts.hosts.get().length, world.book.size]).toEqual([0, 0])
})

test('a removed host is closed and forgotten', async () => {
  const world = new World()
  saved(world)
  const { hosts } = await open(world)
  await world.link.succeed()
  await say(world.link, [record(1)])
  expect(world.letGo).toEqual([])
  await hosts.remove(HOST.id)
  await settle()
  expect(world.link.closed).toBe(true)
  expect(world.letGo).toEqual([HOST.id])
  expect(hosts.hosts.get()).toEqual([])
  expect([world.book.size, world.cache.size]).toEqual([0, 0])
})

test('what led to the door of a removed host is let go', async () => {
  const world = new World()
  byCode(world)
  const { hosts } = await open(world)
  await world.link.succeed()
  expect(world.doorsLetGo).toEqual([])
  await hosts.remove('laptop')
  await settle()
  expect(world.doorsLetGo).toEqual([CODE.door.endpoint])
})

const REGISTRATION: PushRegistration = { address: { kind: 'fcm', value: 'phone' }, key: new Uint8Array(32) }

/** What a host is told of notifications. */
const told = (link: FakeLink) => link.asked.filter(({ channel }) => channel.startsWith('push:')).map(({ channel, payload }) => [channel, payload])

test('a host is told on each connection where notifications go, and at once when that changes', async () => {
  const world = new World()
  saved(world)
  let registration: PushRegistration | null = REGISTRATION
  let changed = () => {}
  world.push = { registration: async () => registration, subscribe: (listener) => void (changed = listener), stand: () => {} }
  await open(world)
  await world.link.succeed()
  expect(told(world.link)).toEqual([['push:register', REGISTRATION]])
  registration = null
  changed()
  await settle()
  expect(told(world.link)).toEqual([['push:register', REGISTRATION], ['push:unregister', null]])
  await world.link.lose()
  await world.clock.step(1_000)
  await world.link.succeed()
  expect(world.links).toHaveLength(2)
  expect(told(world.link)).toEqual([['push:unregister', null]])
  // One that is older than notifications.
  world.link.asked.find(({ channel }) => channel === 'push:unregister')?.fail(new RequestFailed('refused', 'unknownChannel', 'not served'))
  await settle()
  expect(world.logged).toEqual([])
})

test('notifications are held against the sessions once on each connection, when it has listed them', async () => {
  const world = new World()
  saved(world)
  const stood: unknown[] = []
  world.push = {
    registration: async () => null,
    subscribe: () => {},
    stand: (host, sessions) => void stood.push([host, sessions.map(({ id, state }) => [id, state])])
  }
  await open(world)
  await world.link.succeed()
  expect(stood).toEqual([])
  await say(world.link, [record(1), record(2)], { id: 2, waitingFor: 'Run it?' })
  const first = [HOST.id, [[1, 'working'], [2, 'waiting']]]
  world.link.subscriber('session:activity').snapshot([])
  await settle()
  expect(stood).toEqual([first])
  await world.link.lose()
  await world.clock.step(1_000)
  await world.link.succeed()
  await say(world.link, [record(1)])
  expect(stood).toEqual([first, [HOST.id, [[1, 'working']]]])
})

test('notifications are held against the sessions again when the app comes to the front', async () => {
  const world = new World()
  saved(world)
  const stood: unknown[] = []
  world.push = {
    registration: async () => null,
    subscribe: () => {},
    stand: (_, sessions) => void stood.push(sessions.map(({ id, state }) => [id, state]))
  }
  const { hosts } = await open(world)
  const move = async (inFront: boolean) => {
    hosts.phoneChanged({ inFront, network: { connected: true, via: 'wifi', kind: 'wifi' } })
    await settle()
  }
  const used = () => world.link.asked.filter(({ channel }) => channel === 'client:used').at(-1)
  await world.link.succeed()
  await say(world.link, [record(1)], { id: 1, waitingFor: 'Run it?' })
  await move(false)
  stood.length = 0
  await move(true)
  // It was answered elsewhere meanwhile, which the host says first.
  world.link.subscriber('session:activity').snapshot([{ id: 1, activity: 'busy', waitingFor: null, message: null }])
  await settle()
  expect(stood).toEqual([])
  used()?.answer(null)
  await settle()
  expect(stood).toEqual([[[1, 'working']]])
})

test('a host is told once each time the app comes to the front, on the connection there is or the next', async () => {
  const world = new World()
  saved(world)
  world.push = { registration: async () => null, subscribe: () => {}, stand: () => {} }
  const { hosts } = await open(world)
  const used = (link: FakeLink) => link.asked.filter(({ channel }) => channel === 'client:used')
  const move = async (inFront: boolean, via = 'wifi') => {
    hosts.phoneChanged({ inFront, network: { connected: true, via, kind: 'other' } })
    await settle()
  }
  await world.link.succeed()
  expect(used(world.link)).toHaveLength(1)
  // Its connection ended before the answer.
  used(world.link)[0]?.fail(new RequestFailed('offline', null, 'gone'))
  await world.link.lose()
  await world.clock.step(1_000)
  await world.link.succeed()
  expect(world.links).toHaveLength(2)
  expect(used(world.link)).toHaveLength(1)
  used(world.link)[0]?.answer(null)
  await settle()

  // Made again while nobody came to the app, it says nothing.
  await world.link.lose()
  await world.clock.step(2_000)
  await world.link.succeed()
  expect(world.links).toHaveLength(3)
  expect(used(world.link)).toHaveLength(0)
  await move(false)
  expect(used(world.link)).toHaveLength(0)
  await move(true)
  expect(used(world.links.at(-1) as FakeLink)).toHaveLength(1)
  // An older host.
  used(world.link)[0]?.fail(new RequestFailed('refused', 'unknownChannel', 'not served'))
  await settle()
  expect(world.logged).toEqual([])
})

test('a host is told that the app is in front though the connection it came back on was dead', async () => {
  const world = new World()
  saved(world)
  world.push = { registration: async () => null, subscribe: () => {}, stand: () => {} }
  const { hosts } = await open(world)
  const used = (link: FakeLink) => link.asked.filter(({ channel }) => channel === 'client:used')
  const old = world.link
  await old.succeed()
  used(old)[0]?.answer(null)
  for (const inFront of [false, true]) {
    hosts.phoneChanged({ inFront, network: { connected: true, via: 'wifi', kind: 'wifi' } })
    await settle()
  }
  expect(used(old)).toHaveLength(2)
  await world.clock.step(250)
  expect(world.links).toHaveLength(2)
  await world.link.succeed()
  // The old one is found out only now.
  used(old)[1]?.fail(new RequestFailed('offline', null, 'gone'))
  await settle()
  expect(used(world.link)).toHaveLength(1)
  expect(used(old)).toHaveLength(2)
})

test('a removed host is told to send nothing more, and not waited for when it is silent', async () => {
  const world = new World()
  saved(world)
  world.push = { registration: async () => REGISTRATION, subscribe: () => {}, stand: () => {} }
  const { hosts } = await open(world)
  await world.link.succeed()
  const removing = hosts.remove(HOST.id)
  await settle()
  expect(told(world.link).at(-1)).toEqual(['push:unregister', null])
  expect(world.link.closed).toBe(false)
  await world.clock.step(2_000)
  await removing
  expect(world.link.closed).toBe(true)
})

test('a host says where it is from anywhere, and that is kept for the next connection until it says otherwise', async () => {
  const world = new World()
  saved(world)
  const { hosts, host } = await open(world)
  await world.link.succeed()
  await say(world.link, [])
  const address = { key: 'aa', secret: 'bb', relays: ['https://relay.example'] }
  const sayRoute = async (state: RouteState) => {
    world.link.subscriber('route:state').event(state)
    await settle()
  }
  const kept = () => world.book.get(HOST.id)?.known?.route ?? null
  world.link.subscriber('route:state').snapshot({ address: null, joined: false, problem: null })
  expect(kept()).toBeNull()
  await sayRoute({ address, joined: false, problem: null })
  expect(kept()).toEqual(address)
  expect(host.route.get()?.joined).toBe(false)

  // What the next connection learns of the host leaves the address.
  await world.link.lose()
  await world.clock.step(1_000)
  expect(world.link.known?.route).toEqual(address)
  await world.link.succeed()
  await say(world.link, [])
  expect(kept()).toEqual(address)
  world.link.throughRelay = true
  expect(host.relayed()).toBe(true)

  // Trouble is not the end of it. Turned off, it is, and so is another computer in its place.
  await sayRoute({ address: null, joined: false, problem: 'The key cannot be read.' })
  expect(kept()).toEqual(address)
  await sayRoute({ address: null, joined: false, problem: null })
  expect(kept()).toBeNull()
  await sayRoute({ address, joined: true, problem: null })
  await hosts.change(HOST.id, HOST.name, HOST.address)
  expect(kept()).toEqual(address)
  await hosts.change(HOST.id, HOST.name, { ...HOST.address, host: 'other.example' })
  expect(kept()).toBeNull()
  expect(world.logged).toEqual([])
})

test('a host’s terminals are as it lists them, stay while it is away, and one is closed once it says so', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  await say(world.link, [])
  const terminal = (id: number) => ({ id, folder: '/work', shell: '/bin/zsh', title: null, running: [], startedAtMs: id, openedBy: null })
  const shown = () => [host.terminals.get().current, ...host.terminals.get().list.map(({ id }) => id)]
  expect(shown()).toEqual([false])
  world.link.subscriber('pterm:list').snapshot([terminal(1), terminal(2)])
  expect(shown()).toEqual([true, 1, 2])
  const closing = host.closeTerminal(terminal(1))
  const asked = world.link.asked.find(({ channel }) => channel === 'pterm:close')
  expect(asked?.payload).toEqual({ id: 1 })
  expect(shown()).toEqual([true, 1, 2])
  asked?.answer(null)
  await closing
  expect(shown()).toEqual([true, 2])
  await world.link.lose()
  expect(shown()).toEqual([false, 2])
})

const CRASH = { status: 'exited', exitCode: 3, endedBy: 'exited', endedAt: new Date(START - 1_000).toISOString() } as const
const crashedOf = (host: { sessions: { get(): HostSessions } }) => (host.sessions.get().crashed ?? []).map(({ id }) => id)

test('a session that crashes leaves the list at once and is kept until its conversation runs again', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  const { link } = world
  const started = record(1, { conversationId: 'c1', agent: 'reviewer' })
  await say(link, [started, record(2), record(3)])
  link.subscriber('session:exit').event({ ...started, ...CRASH })
  link.subscriber('session:exit').event(record(2, { ...CRASH, endedBy: 'person', stopped: true }))
  link.subscriber('session:exit').event(record(3, { ...CRASH, exitCode: 0 }))
  expect(host.sessions.get().list).toEqual([])
  expect(host.sessions.get().crashed).toMatchObject([
    { id: 1, state: 'crashed', detail: 'Exited with code 3', since: START - 1_000, conversationId: 'c1', agent: 'reviewer' }
  ])
  // It is there after the app was ended, too.
  await settle()
  expect(world.cache.get(HOST.id)?.crashed).toHaveLength(1)
  // Resumed on another device.
  await link.list([])
  await link.list([record(7, { conversationId: 'c1' })])
  expect(crashedOf(host)).toEqual([])
})

/** The host answers a connection's first list with `records`, and does nothing else. */
async function listOn(link: FakeLink, records: SessionRecord[]) {
  link.subscriber('session:activity').snapshot([])
  link.subscriber('sessions:overview').snapshot({ sessions: [], readAtMs: START })
  await link.list(records)
}

test('the sessions that crashed are those the host says on each connection, seen here before or not', async () => {
  const world = new World()
  saved(world)
  const crash = (id: number) => record(id, { ...CRASH, conversationId: `c${id}` })
  const stood: number[][] = []
  world.push = {
    registration: async () => null,
    subscribe: () => {},
    stand: (_, sessions) => void stood.push(sessions.map(({ id }) => id))
  }
  const { host } = await open(world)
  // Crashed while the phone was away, never in its list, and the newest first.
  world.link.crashed = [crash(9), crash(5)]
  await world.link.succeed()
  await listOn(world.link, [record(4)])
  expect(crashedOf(host)).toEqual([5, 9])
  expect(host.sessions.get().crashed).toMatchObject([{ state: 'crashed', detail: 'Exited with code 3' }, {}])
  // What was told of them stays with the rest.
  expect(stood).toEqual([[4, 5, 9]])

  // Dismissed here, the host says it all the same, and the app may have been ended since.
  host.dismiss(5)
  expect(crashedOf(host)).toEqual([9])
  await settle()
  const cached = world.cache.get(HOST.id)
  expect(cached?.dismissed).toEqual([5])
  world.crashed = [crash(9), crash(5)]
  const { host: again } = await open(world)
  await world.link.succeed()
  await listOn(world.link, [])
  expect(crashedOf(again)).toEqual([9])

  // Resumed elsewhere, in a session that ended before the phone was back.
  world.crashed = []
  await world.link.lose()
  await world.clock.step(60_000)
  await world.link.succeed()
  await listOn(world.link, [])
  expect(crashedOf(again)).toEqual([])
})

test('a crash told of while the host was asked is kept, and nothing is taken down until the host has said', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  const { link } = world
  link.subscriber('session:activity').snapshot([])
  link.subscriber('sessions:overview').snapshot({ sessions: [], readAtMs: START })
  link.subscriber('session:exit').event(record(1, CRASH))
  await link.list([record(1), record(2)])
  expect(crashedOf(host)).toEqual([1])
  expect(host.sessions.get().list.map(({ id }) => id)).toEqual([2])
})

test('a session that is gone from the list with nobody told how has the host asked which crashed', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  const { link } = world
  await say(link, [record(1), record(2)])
  expect(crashedOf(host)).toEqual([])
  link.crashed = [record(1, CRASH)]
  link.subscriber('session:activity').event([{ id: 2, activity: 'busy', waitingFor: null, message: null }])
  await link.list([record(2)])
  await link.list([record(2)])
  expect(crashedOf(host)).toEqual([1])
  expect(host.sessions.get().list.map(({ id }) => id)).toEqual([2])
})

test("a child's crash is its parent's, and the user's once it outlived that parent", async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  const { link } = world
  const child = (id: number, more = {}) => record(id, { parentId: 1, conversationId: `c${id}`, ...more })
  await say(link, [record(1), child(2), child(3, { outlive: true }), child(4, { outlive: true })])
  const ends = (ended: SessionRecord) => link.subscriber('session:exit').event({ ...ended, ...CRASH })
  ends(child(2))
  ends(child(3, { outlive: true }))
  expect(crashedOf(host)).toEqual([])
  ends(record(1, { conversationId: 'c1' }))
  ends(child(4, { outlive: true }))
  expect(crashedOf(host)).toEqual([1, 4])
})

test('a child that crashes before the first list is left to the host to judge', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  const { link } = world
  link.subscriber('session:activity').snapshot([])
  link.subscriber('sessions:overview').snapshot({ sessions: [], readAtMs: START })
  const crash = record(2, { ...CRASH, parentId: 1, outlive: true })
  link.subscriber('session:exit').event(crash)
  link.crashed = [crash]
  await link.list([record(3)])
  await link.list([record(3)])
  expect(crashedOf(host)).toEqual([2])
})

test('an older host is asked how the sessions ended that the phone had listed', async () => {
  const world = new World()
  world.crashed = null
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  await say(world.link, [
    record(1),
    record(2),
    record(3, { command: 'pnpm test' }),
    record(4),
    record(5, { parentId: 4 })
  ])
  await world.link.lose()
  await world.clock.step(60_000)
  await world.link.succeed()
  const { link } = world
  link.subscriber('session:activity').snapshot([])
  link.subscriber('sessions:overview').snapshot({ sessions: [], readAtMs: START })
  await link.list([record(4)])
  const asked = link.asked.find(({ channel }) => channel === 'session:endings')
  expect(asked?.payload).toEqual({ ids: [1, 2, 3, 5] })
  await sayEnded(link, [
    { id: 1, ...CRASH, durationMs: 1 },
    { id: 2, ...CRASH, endedBy: 'parent', stopped: true, durationMs: 1 },
    { id: 3, ...CRASH, durationMs: 1 },
    { id: 5, ...CRASH, durationMs: 1 }
  ])
  expect(host.sessions.get().list.map(({ id }) => id)).toEqual([4])
  expect(crashedOf(host)).toEqual([1])

  host.dismiss(1)
  expect(crashedOf(host)).toEqual([])
  await settle()
  expect(world.cache.get(HOST.id)?.crashed).toBeUndefined()
})

test('a host that cannot say how sessions ended lists the rest, with none that crashed', async () => {
  const world = new World()
  world.crashed = null
  saved(world)
  world.cache.set(HOST.id, { list: [{ id: 1 }], asOf: START } as unknown as HostSessions)
  const { host } = await open(world)
  await world.link.succeed()
  const { link } = world
  link.subscriber('session:activity').snapshot([])
  link.subscriber('sessions:overview').snapshot({ sessions: [], readAtMs: START })
  await link.list([record(4)])
  link.asked.find(({ channel }) => channel === 'session:endings')?.fail(new RequestFailed('refused', 'unknownChannel', 'no'))
  await settle()
  expect(host.sessions.get()).toMatchObject({ current: true, list: [{ id: 4 }] })
  expect(crashedOf(host)).toEqual([])
})

test('a crashed session is resumed as it was launched, and its page has the new one at once', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  const { link } = world
  await say(link, [record(1, { conversationId: 'c1' })])
  link.subscriber('session:exit').event(record(1, { ...CRASH, conversationId: 'c1' }))
  link.asked.length = 0
  const grid = { cols: 50, rows: 40 }
  const resumed = host.resume({ sessionId: 1, conversationId: 'c1', agent: 'reviewer' }, grid)
  const [asked] = link.asked
  expect(asked).toMatchObject({ channel: 'history:resume', payload: { sessionId: 'c1', session: 1, agent: 'reviewer', ...grid } })
  asked?.answer({ session: record(7, { conversationId: 'c1' }), warnings: ['Its profile is gone.'] })
  expect(await resumed).toEqual({ id: 7, warnings: ['Its profile is gone.'] })
  expect(host.sessions.get().list.map(({ id }) => id)).toEqual([7])
  expect(crashedOf(host)).toEqual([])

  // One from History that Floti did not run is known by its conversation alone.
  link.asked.length = 0
  void host.resume({ sessionId: null, conversationId: 'c3', agent: null }, grid)
  expect(link.asked[0]).toMatchObject({ channel: 'history:resume', payload: { sessionId: 'c3', ...grid } })
  expect(link.asked[0]?.payload).not.toHaveProperty('session')

  // One opened from a notification says no agent, which its host's history has.
  link.asked.length = 0
  void host.resume({ sessionId: 8, conversationId: 'c2', agent: undefined }, grid)
  link.asked[0]?.answer({ sessions: [{ sessionId: 'c1' }, { sessionId: 'c2', agent: 'lead' }] })
  await settle()
  expect(link.asked[1]).toMatchObject({ channel: 'history:resume', payload: { sessionId: 'c2', agent: 'lead' } })
})

test('a working session on a local model says what it does before it answers', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed()
  await say(world.link, [record(1)])
  world.link.subscriber('session:activity').event([
    { id: 1, activity: 'busy', waitingFor: null, message: null, doing: { kind: 'readingMessage' }, progress: 64 }
  ])
  await settle()
  expect(host.sessions.get().list[0]).toMatchObject({ state: 'working', doing: { kind: 'readingMessage' }, progress: 64 })
})

test('timings are asked after and sent once the list and the chat have come, and nothing of them shows', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  const taken = { major: 4, minor: 51 }
  await world.link.succeed(undefined, undefined, taken)
  const { link } = world
  link.goes = { byRoute: true }
  host.show(1)
  host.subscribe('session:conversation', { hostSessionId: 1 }, { event: () => {} })
  await say(link, [record(1)])
  expect(link.asked).toEqual([])
  link.subscriber('session:conversation').snapshot({ tookMs: 7 })
  await settle()
  expect(link.asked).toEqual([])
  host.opened.drawn(1)
  await settle()
  const wanted = link.asked.shift()
  expect(wanted?.channel).toBe('timings:wanted')
  wanted?.answer(true)
  await settle()
  const add = link.asked.shift()
  expect(add?.channel).toBe('timings:add')
  expect(add?.payload).toMatchObject([
    { timing: { kind: 'connection', made: true, steps: { tcp: 800 }, way: 'direct', network: 'wifi' } },
    { timing: { kind: 'opening', hostMs: 7, drawnMs: 0 } }
  ])
  add?.fail(new RequestFailed('refused', 'internal', 'no'))
  await settle()
  expect(world.logged).toEqual([])
  expect(host.state.get()).toMatchObject({ state: 'online' })

  // One that fails is kept until there is a connection, with what failed before.
  await link.lose()
  await world.clock.step(1_000)
  await world.link.fail(UNREACHABLE)
  await world.clock.step(5_000)
  expect(world.links).toHaveLength(3)
  await world.link.succeed(undefined, undefined, taken)
  await say(world.link, [record(1)])
  world.link.subscriber('session:conversation').snapshot({})
  await settle()
  world.link.asked.shift()?.answer(true)
  await settle()
  expect(world.link.asked.at(-1)?.payload).toMatchObject([
    { timing: { made: true } },
    { timing: { kind: 'opening' } },
    { agoMs: 5_000, timing: { made: false } },
    { agoMs: 0, timing: { made: true } }
  ])
})

test('timings wait while anything the app asked for has no answer', async () => {
  const world = new World()
  saved(world)
  const { host } = await open(world)
  await world.link.succeed(undefined, undefined, { major: 4, minor: 51 })
  const reading = host.request('conversation:before', { hostSessionId: 1, before: 'b', limit: 30 })
  await say(world.link, [record(1)])
  await settle()
  const [asked] = world.link.asked
  expect(world.link.asked.map(({ channel }) => channel)).toEqual(['conversation:before'])
  asked?.fail(new RequestFailed('refused', 'internal', 'no'))
  await expect(reading).rejects.toThrow('no')
  await settle()
  expect(world.link.asked.map(({ channel }) => channel)).toEqual(['conversation:before', 'timings:wanted'])
})

test('a host from before timings is asked nothing of them', async () => {
  const world = new World()
  saved(world)
  await open(world)
  await world.link.succeed()
  await say(world.link, [record(1)])
  await settle()
  expect(world.link.asked).toEqual([])
  expect(world.logged).toEqual([])
})
