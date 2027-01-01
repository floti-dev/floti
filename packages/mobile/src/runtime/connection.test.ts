import { expect, test } from 'vitest'
import { Connector, type Phone } from './connection'
import type { FakeLink } from './testkit'
import { HOST, KEY_REFUSED, settle, UNREACHABLE, WELCOME, World } from './testkit'
import type { HostProblem } from './types'

const WIFI = { connected: true, via: 'wifi', kind: 'wifi' } as const
const MOBILE = { connected: true, via: 'mobile', kind: 'mobile' } as const
const NONE = { connected: false, via: 'none', kind: 'unknown' } as const

function begin({ trial = false, phone }: { trial?: boolean; phone?: Phone } = {}) {
  const world = new World()
  const carried: (FakeLink | null)[] = []
  const connector = new Connector({
    clock: world.clock,
    dial: world.dial,
    addKey: world.addKey,
    phone: phone ?? world.phone,
    target: () => ({ host: HOST, known: null, code: null }),
    trial: () => trial,
    carry: (link) => carried.push(link as FakeLink | null),
    failed: () => {},
    learned: () => {}
  })
  connector.start()
  return { world, connector, carried, clock: world.clock, state: () => connector.state.get() }
}

async function online() {
  const begun = begin()
  await begun.world.link.succeed()
  return { ...begun, first: begun.world.link }
}

test('a connection goes from reaching the computer to asking for floti to online', async () => {
  const { world, state, carried } = begin()
  expect(state()).toEqual({ state: 'connecting', step: 'reaching', after: null })
  world.link.events.loggedIn()
  expect(state()).toEqual({ state: 'connecting', step: 'asking', after: null })
  await world.link.succeed()
  expect(state()).toEqual({ state: 'online', welcome: WELCOME })
  expect(carried).toEqual([world.link])
})

test('attempts that fail wait 1 s, doubling to 30 s', async () => {
  const { world, clock, state } = begin()
  for (const wait of [1, 2, 4, 8, 16, 30, 30]) {
    const before = world.links.length
    await world.link.fail(UNREACHABLE)
    expect(state()).toEqual({ state: 'offline', problem: UNREACHABLE, retries: true })
    await clock.step(wait * 1000 - 1)
    expect(world.links).toHaveLength(before)
    await clock.step(1)
    expect(world.links).toHaveLength(before + 1)
    expect(state()).toEqual({ state: 'connecting', step: 'reaching', after: UNREACHABLE })
  }
})

test('a steady connection that ends is made again at once', async () => {
  const { world, clock, state, carried, first } = await online()
  await clock.step(10_000)
  await first.lose()
  expect(first.closed).toBe(true)
  expect(carried.at(-1)).toBeNull()
  expect(world.links).toHaveLength(2)
  expect(state().state).toBe('connecting')
})

test('a connection that ends as soon as it is made waits as a failure does', async () => {
  const { world, clock, first } = await online()
  await first.lose()
  expect(world.links).toHaveLength(1)
  await clock.step(1_000)
  await world.link.succeed()
  await world.link.lose()
  await clock.step(1_999)
  expect(world.links).toHaveLength(2)
  await clock.step(1)
  expect(world.links).toHaveLength(3)
})

const FOR_THE_USER: HostProblem[] = [
  KEY_REFUSED,
  { kind: 'sshHostKeyChanged', pinned: 'a', offered: 'b' },
  { kind: 'hostKeyChanged', pinned: 'a' },
  { kind: 'flotiNotFound' },
  { kind: 'versionMismatch', update: 'app' },
  { kind: 'noCommonAlgorithm', reason: 'none' },
  { kind: 'notLetIn' },
  { kind: 'codeSpent' }
]
test.each(FOR_THE_USER)('$kind waits for the user, whatever the phone does', async (problem) => {
  const { world, connector, clock, state } = begin()
  await world.link.fail(problem)
  await clock.step(600_000)
  connector.phoneChanged({ inFront: true, network: NONE })
  connector.phoneChanged({ inFront: false, network: MOBILE })
  connector.phoneChanged({ inFront: true, network: MOBILE })
  expect(world.links).toHaveLength(1)
  expect(state()).toEqual({ state: 'offline', problem, retries: false })
  connector.retry()
  expect(world.links).toHaveLength(2)
})

test('a phone that is removed while it is connected is not brought back by itself', async () => {
  const { world, clock, state, carried, first } = await online()
  await clock.step(10_000)
  await first.lose({ kind: 'notLetIn' })
  await clock.step(600_000)
  expect(world.links).toHaveLength(1)
  expect(carried.at(-1)).toBeNull()
  expect(state()).toEqual({ state: 'offline', problem: { kind: 'notLetIn' }, retries: false })
})

const NOT_FOR_THE_USER: HostProblem[] = [{ kind: 'routeElsewhere' }, { kind: 'hostFull' }]
test.each(NOT_FOR_THE_USER)('$kind does not stop the tries', async (problem) => {
  const { world, clock, state } = begin()
  await world.link.fail(problem)
  expect(state()).toMatchObject({ state: 'offline', retries: true })
  await clock.step(1_000)
  expect(world.links).toHaveLength(2)
})

test('a host being added is tried once', async () => {
  const { world, clock, state } = begin({ trial: true })
  await world.link.fail(UNREACHABLE)
  await clock.step(600_000)
  expect(world.links).toHaveLength(1)
  expect(state()).toEqual({ state: 'offline', problem: UNREACHABLE, retries: false })
})

test('a host being added that failed as the network went says so, and still waits for the user', async () => {
  const { world, connector, clock, state } = begin({ trial: true })
  await world.link.fail(UNREACHABLE)
  connector.phoneChanged({ inFront: true, network: NONE })
  expect(state()).toEqual({ state: 'offline', problem: { kind: 'noNetwork' }, retries: false })
  connector.phoneChanged({ inFront: true, network: WIFI })
  await clock.step(600_000)
  expect(world.links).toHaveLength(1)
  connector.retry()
  expect(world.links).toHaveLength(2)
})

async function refused() {
  const begun = begin({ trial: true })
  await begun.world.link.fail(KEY_REFUSED)
  return begun
}

test('a password adds the key, and the login and the connection after it are held to the key first seen', async () => {
  const { world, connector, state } = await refused()
  const added = connector.letIn('correct horse')
  const [login] = world.logins
  expect(login).toMatchObject({ sshHostKey: 'ssh-ed25519 SEEN', password: 'correct horse' })
  // Nothing else is begun beside it.
  connector.retry()
  expect(await connector.letIn('again')).toBeNull()
  expect([world.logins.length, world.links.length]).toEqual([1, 1])
  await login?.answer(null)
  expect(await added).toBeNull()
  expect(world.links.map(({ first }) => first.sshHostKey)).toEqual([null, 'ssh-ed25519 SEEN'])
  expect(state().state).toBe('connecting')
  await world.link.succeed()
  expect(state().state).toBe('online')
})

test('a password that did not add the key says why, and can be given again', async () => {
  const { world, connector, state } = await refused()
  const first = connector.letIn('wrong')
  await world.logins[0]?.answer({ kind: 'wrongPassword' })
  expect(await first).toEqual({ kind: 'wrongPassword' })
  expect(world.links).toHaveLength(1)
  expect(state()).toEqual({ state: 'offline', problem: KEY_REFUSED, retries: false })
  void connector.letIn('correct horse')
  expect(world.logins).toHaveLength(2)
})

test('a login that is not made is the host’s problem', async () => {
  const { world, connector, state } = await refused()
  const problem: HostProblem = { kind: 'sshHostKeyChanged', pinned: 'a', offered: 'b' }
  const added = connector.letIn('correct horse')
  await world.logins[0]?.fail(problem)
  expect(await added).toBeNull()
  expect(world.links).toHaveLength(1)
  expect(state()).toEqual({ state: 'offline', problem, retries: false })
})

test('a host given up while its key is added is not connected to', async () => {
  const { world, connector } = await refused()
  void connector.letIn('correct horse')
  connector.stop()
  expect(world.logins[0]?.signal.aborted).toBe(true)
  await world.logins[0]?.answer(null)
  expect(world.links).toHaveLength(1)
})

test('a key added while the app is behind is used once it is in front', async () => {
  const { world, connector, state } = await refused()
  void connector.letIn('correct horse')
  connector.phoneChanged({ inFront: false, network: WIFI })
  await world.logins[0]?.answer(null)
  expect(world.links).toHaveLength(1)
  expect(state().state).toBe('connecting')
  connector.phoneChanged({ inFront: true, network: WIFI })
  expect(world.links).toHaveLength(2)
})

test('without a network it is offline at once, and it connects when there is one', async () => {
  const { world, connector, clock, state, first } = await online()
  connector.phoneChanged({ inFront: true, network: NONE })
  expect(first.closed).toBe(true)
  expect(state()).toEqual({ state: 'offline', problem: { kind: 'noNetwork' }, retries: true })
  await clock.step(600_000)
  expect(world.links).toHaveLength(1)
  connector.phoneChanged({ inFront: true, network: MOBILE })
  expect(world.links).toHaveLength(2)
})

test('another network cuts a wait short', async () => {
  const { world, connector } = begin()
  await world.link.fail(UNREACHABLE)
  connector.phoneChanged({ inFront: true, network: MOBILE })
  expect(world.links).toHaveLength(2)
})

test('the user asking begins an attempt afresh, unless it has got in', async () => {
  const { world, connector } = begin()
  const [first] = world.links
  connector.retry()
  expect(first?.closed).toBe(true)
  expect(world.links).toHaveLength(2)
  world.link.events.loggedIn()
  connector.retry()
  expect(world.links).toHaveLength(2)
  expect(world.link.closed).toBe(false)
})

test('a connection that says nothing is made again at once, and after that as a failure is', async () => {
  const { world, connector, clock, state, first } = await online()
  connector.unanswered(first)
  expect(first.closed).toBe(true)
  expect(world.links).toHaveLength(2)
  expect(state().state).toBe('connecting')
  // One that is gone has nothing more to say.
  connector.unanswered(first)
  await world.link.succeed()
  connector.unanswered(world.link)
  expect(state().state).toBe('offline')
  await clock.step(1_000)
  expect(world.links).toHaveLength(3)
})

test('behind, it neither waits nor tries, and at the front it tries at once', async () => {
  const { world, connector, clock } = begin()
  connector.phoneChanged({ inFront: false, network: WIFI })
  expect(world.link.closed).toBe(true)
  expect(clock.waiting).toBe(0)
  connector.phoneChanged({ inFront: true, network: WIFI })
  expect(world.links).toHaveLength(2)
})

test('a connection lost while behind is made again at the front', async () => {
  const { world, connector, clock, state, first } = await online()
  await clock.step(60_000)
  connector.phoneChanged({ inFront: false, network: WIFI })
  await first.lose()
  expect(state().state).toBe('offline')
  expect(world.links).toHaveLength(1)
  connector.phoneChanged({ inFront: true, network: WIFI })
  expect(world.links).toHaveLength(2)
})

async function resumed() {
  const begun = await online()
  await begun.clock.step(60_000)
  begun.connector.phoneChanged({ inFront: false, network: WIFI })
  begun.connector.phoneChanged({ inFront: true, network: WIFI })
  return begun
}

test('on resume, a connection that answers is kept and no other is made', async () => {
  const { world, clock, state, first } = await resumed()
  first.probes[0]?.(true)
  await settle()
  await clock.step(60_000)
  expect(world.links).toHaveLength(1)
  expect(first.closed).toBe(false)
  expect(state().state).toBe('online')
})

test('on resume, a connection that answers late still wins over one not yet made', async () => {
  const { world, clock, state, first } = await resumed()
  await clock.step(1_000)
  expect(state().state).toBe('connecting')
  first.probes[0]?.(true)
  await settle()
  expect(world.links).toHaveLength(2)
  expect(world.link.closed).toBe(true)
  expect(first.closed).toBe(false)
  expect(state().state).toBe('online')
})

test('on resume, a new connection wins over one that has not answered', async () => {
  const { world, clock, carried, state, first } = await resumed()
  await clock.step(250)
  await world.link.succeed()
  expect(first.closed).toBe(true)
  expect(carried.at(-1)).toBe(world.link)
  first.probes[0]?.(false)
  await first.lose()
  expect(state().state).toBe('online')
  expect(world.link.closed).toBe(false)
})

test('on resume, a dead connection gives way to the one being made', async () => {
  const { world, clock, carried, state, first } = await resumed()
  await clock.step(250)
  first.probes[0]?.(false)
  await settle()
  expect(first.closed).toBe(true)
  expect(carried.at(-1)).toBeNull()
  expect(world.links).toHaveLength(2)
  expect(state().state).toBe('connecting')
  await world.link.succeed()
  expect(state().state).toBe('online')
})

test('on resume, a slow connection has twice its last round trip before another is begun', async () => {
  for (const [welcome, headStart] of [
    [50, 250],
    [700, 1_400],
    [9_000, 2_000]
  ] as const) {
    const { world, connector, clock } = begin()
    world.link.times = { welcome }
    await world.link.succeed()
    connector.phoneChanged({ inFront: false, network: WIFI })
    connector.phoneChanged({ inFront: true, network: WIFI })
    await clock.step(headStart - 1)
    expect(world.links).toHaveLength(1)
    await clock.step(1)
    expect(world.links).toHaveLength(2)
  }
})

test('after a long absence another connection is begun at once, and the old one may still answer', async () => {
  for (const [away, links] of [
    [29_999, 1],
    [30_000, 2]
  ] as const) {
    const { world, connector, clock, state, first } = await online()
    connector.phoneChanged({ inFront: false, network: WIFI })
    await clock.step(away)
    connector.phoneChanged({ inFront: true, network: WIFI })
    expect(world.links).toHaveLength(links)
    first.probes[0]?.(true)
    await settle()
    expect(first.closed).toBe(false)
    expect(state().state).toBe('online')
    await clock.step(5_000)
    expect(world.links.filter((link) => !link.closed)).toEqual([first])
  }
})

test('on resume, a connection by which something still comes is kept until it is silent', async () => {
  const { world, clock, first } = await resumed()
  let silentSince: number | null = null
  first.quietFor = () => (silentSince === null ? 100 : clock.now() - silentSince)
  for (let asked = 0; asked < 4; asked++) {
    await clock.step(5_000)
    first.probes[asked]?.(false)
    await settle()
  }
  expect(first.probes).toHaveLength(5)
  expect(world.links).toHaveLength(1)
  silentSince = clock.now()
  await clock.step(5_000)
  expect(world.links).toHaveLength(2)
  first.probes[4]?.(false)
  await settle()
  expect(first.closed).toBe(true)
})

test('on resume, a connection that has ended is not asked again, however lately something came by it', async () => {
  const { world, clock, state, first } = await resumed()
  first.quietFor = () => 272
  await clock.step(1)
  first.probes[0]?.(false)
  await settle()
  expect(first.probes).toHaveLength(1)
  expect(first.closed).toBe(true)
  expect(world.links).toHaveLength(2)
  await world.link.succeed()
  expect(state().state).toBe('online')
})

test('on resume, a new connection that fails leaves the old one to answer', async () => {
  const { world, clock, state, first } = await resumed()
  await clock.step(250)
  await world.link.fail(UNREACHABLE)
  expect(first.closed).toBe(false)
  first.probes[0]?.(true)
  await settle()
  expect(state().state).toBe('online')
})

test('a race cut off by going behind leaves the connection to the next one', async () => {
  const { world, connector, clock, first } = await resumed()
  await clock.step(1_000)
  connector.phoneChanged({ inFront: false, network: WIFI })
  expect(world.link.closed).toBe(true)
  expect(clock.waiting).toBe(0)
  connector.phoneChanged({ inFront: true, network: WIFI })
  first.probes[0]?.(false)
  await settle()
  expect(first.closed).toBe(false)
  first.probes[1]?.(true)
  await settle()
  expect(connector.state.get().state).toBe('online')
})

test('stopped, it ends what there is and begins nothing', async () => {
  const { world, connector, first } = await online()
  connector.stop()
  expect(first.closed).toBe(true)
  connector.phoneChanged({ inFront: true, network: MOBILE })
  connector.retry()
  expect(world.links).toHaveLength(1)
})

test('an attempt that was given up is closed when it is made after all', async () => {
  const { world, connector, state } = begin()
  const given = world.link
  connector.startOver()
  await given.succeed()
  expect(given.closed).toBe(true)
  expect(state().state).toBe('connecting')
  expect(world.links).toHaveLength(2)
})
