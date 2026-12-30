import { expect, test } from 'vitest'
import { CODE } from '../runtime/testkit'
import type { HostRuntime, HostSession, HostState, HostTerminal, HostTerminals } from '../runtime/types'
import { nameFrom, parseTarget, targetOf } from './address'
import { whatToDo } from './code'
import { commandInRow } from './asking'
import { ago, awayOf, finding, homeOf, needingYou } from './home'
import { installWays } from './install'
import { explain, explainKey } from './problems'

test.each([
  ['dev@studio.example', { user: 'dev', host: 'studio.example', port: 22 }],
  [' dev@10.0.0.4:2222 ', { user: 'dev', host: '10.0.0.4', port: 2222 }],
  ['DOMAIN\\dev@studio', { user: 'DOMAIN\\dev', host: 'studio', port: 22 }],
  ['me@corp@studio', { user: 'me@corp', host: 'studio', port: 22 }],
  ['dev@[fd00::1]:2222', { user: 'dev', host: 'fd00::1', port: 2222 }]
])('%s is read as an SSH target, and written back', (text, address) => {
  expect(parseTarget(text)).toEqual({ address })
  expect(targetOf(address)).toBe(text.trim())
})

test.each(['studio', '@studio', 'dev@', 'dev@studio:', 'dev@studio:0', 'dev@studio:99999', 'dev@fd00::1', 'dev@studio -p 2222'])(
  '%s is not an SSH target',
  (text) => expect(parseTarget(text)).toHaveProperty('error')
)

test('a host with no name given takes the first part of its own, or its whole address', () => {
  expect(nameFrom({ user: 'dev', host: 'studio.example', port: 22 })).toBe('studio')
  expect(nameFrom({ user: 'dev', host: '10.0.0.4', port: 22 })).toBe('10.0.0.4')
})

test('every way to install the key writes the whole line, on a line of its own', () => {
  const line = 'ecdsa-sha2-nistp256 AAAA floti-phone'
  const [unix, windows] = installWays(line, 'studio').map(({ command }) => command)
  expect(unix).toContain(`printf '\\n%s\\n' '${line}' >> ~/.ssh/authorized_keys`)
  expect(windows).toContain(`"$HOME\\.ssh\\authorized_keys" "\`n${line}"`)
  expect(windows).toContain(`\\ssh\\administrators_authorized_keys" "\`n${line}"`)
  expect(windows).toContain('/inheritance:r')
})

const session = (id: number, more: Partial<HostSession> = {}): HostSession => ({
  id,
  name: `session ${id}`,
  title: null,
  backend: 'claude-code',
  folder: '/work',
  branch: null,
  parentId: null,
  parentName: null,
  outlives: false,
  command: null,
  state: 'working',
  since: null,
  detail: null,
  ...more
})
const host = (id: string) => ({ id, name: id, address: { user: 'dev', host: id, port: 22 } })
const ONLINE = { state: 'online' } as HostState
const NO_PANELS = { owners: new Map(), groups: null }
const NONE: HostTerminals = { list: [], current: true }
const NO_NETWORK: HostState = { state: 'offline', problem: { kind: 'noNetwork' }, retries: true }

test('what waits for the user comes first, from every host, and not again under its host', () => {
  const home = homeOf([
    { host: host('studio'), state: ONLINE, sessions: { asOf: 1, current: true, list: [session(1, { state: 'waiting', since: 10 }), session(2)] }, terminals: NONE, panels: NO_PANELS },
    { host: host('attic'), state: NO_NETWORK, sessions: { asOf: 1, list: [session(1, { state: 'waiting', since: 20 })] }, terminals: NONE, panels: NO_PANELS }
  ])
  expect(home.needsYou.map(({ host, live }) => [host.id, live])).toEqual([
    ['attic', false],
    ['studio', true]
  ])
  expect(home.hosts.map(({ rows }) => rows.map(({ session }) => session.id))).toEqual([[2], []])
  expect(home.noNetwork).toBe(false)
})

test('sessions are live only once the connection there is has given them', () => {
  const list = [session(1, { state: 'waiting' }), session(2)]
  const live = (state: HostState, current?: boolean) => {
    const { needsYou, hosts } = homeOf([{ host: host('studio'), state, sessions: { asOf: 1, list, current }, terminals: NONE, panels: NO_PANELS }])
    return [...needsYou, ...(hosts[0]?.rows ?? [])].map(({ live }) => live)
  }
  expect(live(ONLINE)).toEqual([false, false])
  expect(live(ONLINE, false)).toEqual([false, false])
  expect(live(NO_NETWORK, true)).toEqual([false, false])
  expect(live(ONLINE, true)).toEqual([true, true])
})

test('a child stands under its parent, or names it when the parent is elsewhere', () => {
  const child = { parentId: 1, parentName: 'lead' }
  const list = (state: HostSession['state']) => [session(1, { state }), session(2, child), session(3, child), session(4)]
  const rows = (state: HostSession['state']) =>
    homeOf([{ host: host('studio'), state: ONLINE, sessions: { asOf: 1, list: list(state) }, terminals: NONE, panels: NO_PANELS }]).hosts[0]?.rows.map(
      ({ session, child, startedBy }) => [session.id, child, startedBy]
    )
  expect(rows('working')).toEqual([
    [1, false, null],
    [2, 'more', null],
    [3, 'last', null],
    [4, false, null]
  ])
  expect(rows('waiting')).toEqual([
    [2, false, 'lead'],
    [3, false, 'lead'],
    [4, false, null]
  ])
})

test('a host that cannot be reached reads the same between attempts, and one that just dropped is on its way', () => {
  const problem = { kind: 'unreachable', reason: 'timed out' } as const
  const connecting = (after: typeof problem | { kind: 'hostClosed' } | null): HostState => {
    return { state: 'connecting', step: 'reaching', after }
  }
  expect(awayOf({ state: 'offline', problem, retries: true })).toEqual(problem)
  expect(awayOf(connecting(problem))).toEqual(problem)
  expect([connecting(null), connecting({ kind: 'hostClosed' }), ONLINE].map(awayOf)).toEqual([null, null, null])
})

test('a changed Floti host key shows the pinned one, and the one there is now where the host said it', () => {
  const keys = (offered?: string) => explain({ kind: 'hostKeyChanged', pinned: 'ab', offered }, host('studio')).keys
  expect(keys('cd')).toEqual([
    { label: 'Before', value: 'ab' },
    { label: 'Now', value: 'cd' }
  ])
  expect(keys()).toEqual([{ label: 'Before', value: 'ab' }])
})

test('a changed SSH key says how to accept it: a host being added is not there to remove', () => {
  const problem = { kind: 'sshHostKeyChanged', pinned: 'ab', offered: 'cd' } as const
  expect(explain(problem, host('studio')).todo).toContain('remove it and add it again')
  expect(explain(problem, host('studio'), false).todo).toContain('go back and add it again')
})

test('a wrong port at the end of the way from anywhere is said as that, never as another computer', () => {
  const { title, todo, keys } = explain({ kind: 'routeElsewhere' }, host('studio'))
  expect(title).toBe('studio didn’t answer')
  expect(todo).toBe('The SSH port set in Floti on studio, in Settings › Computers & phones, leads to another server.')
  expect(todo).not.toContain('emove')
  expect(keys).toBeUndefined()
})

test('only a host by its own door offers a new code when it does not answer, as its relay may have changed', () => {
  const problem = { kind: 'unreachable', reason: 'timed out' } as const
  const laptop = { id: 'laptop', name: 'Laptop', door: CODE.door }
  expect(explain(problem, laptop)).toMatchObject({ title: 'Laptop didn’t answer', offersCode: true })
  expect(explain(problem, laptop).todo).not.toContain('SSH')
  expect(explain(problem, host('studio')).offersCode).toBe(false)
  expect(explain({ kind: 'notLetIn' }, laptop)).toEqual({ title: 'This phone was removed', offersCode: true })
})

test('a code adds a host, brings back one that was added by a code, and leaves one with an address', () => {
  const there = (host: object | null) => ({
    withKey: (key: string) =>
      host && key === CODE.flotiHostKey ? ({ id: 'laptop', host: { get: () => host } } as unknown as HostRuntime) : undefined
  })
  expect(whatToDo(CODE, there(null))).toEqual({ add: CODE })
  expect(whatToDo(CODE, there({ name: 'Laptop', door: CODE.door }))).toEqual({ renew: 'laptop', code: CODE })
  expect(whatToDo(CODE, there(host('studio')))).toEqual({ says: 'studio is already added' })
  expect(whatToDo('notACode', there(null))).toEqual({ says: 'This isn’t a Floti code' })
  expect(whatToDo('newer', there(null))).toEqual({ says: 'This app needs an update' })
})

test('a password that did not add the key says which of the three it was', () => {
  expect(explainKey({ kind: 'wrongPassword' }, 'Studio')).toEqual({ title: 'That password didn’t work.' })
  expect(explainKey({ kind: 'noPassword' }, 'Studio')).toEqual({ title: 'Studio doesn’t take a password over SSH.' })
  expect(explainKey({ kind: 'notAdded', reason: 'read-only' }, 'Studio')).toEqual({
    title: 'Couldn’t add the key on Studio',
    reason: 'read-only'
  })
})

test('no network is said once, with the time the lists are from', () => {
  const at = (asOf: number) => ({ host: host('studio'), state: NO_NETWORK, sessions: { asOf, list: [] }, terminals: NONE, panels: NO_PANELS })
  expect(homeOf([at(5), at(9)])).toMatchObject({ noNetwork: true, asOf: 9 })
  expect(homeOf([])).toMatchObject({ noNetwork: false, asOf: null })
})

test('a session is found by every word of its names, its folder, its branch or its host', () => {
  const list = [
    session(1, { name: 'tide', title: 'Chart follows the finger', folder: '/home/me/Soundings', branch: 'agent/chart' }),
    session(2, { name: 'locker', label: 'Parcel codes', parentId: 1, parentName: 'tide' })
  ]
  const hosts = [
    { host: host('studio'), state: ONLINE, sessions: { asOf: 1, current: true, list }, terminals: NONE, panels: NO_PANELS },
    { host: host('attic'), state: ONLINE, sessions: { asOf: 1, current: true, list: [session(3)] }, terminals: NONE, panels: NO_PANELS }
  ]
  const found = (typed: string) =>
    finding(hosts, typed).flatMap(({ host, sessions }) => sessions.list.map(({ id }) => `${host.id} ${id}`))
  expect(found('CHART finger')).toEqual(['studio 1'])
  expect(found('soundings studio')).toEqual(['studio 1'])
  expect(found('parcel')).toEqual(['studio 2'])
  expect(found('attic')).toEqual(['attic 3'])
  expect(found('chart parcel')).toEqual([])
  expect(finding(hosts, '  ')).toBe(hosts)
  // Its parent is not among those found, so it says whose it is.
  expect(homeOf(finding(hosts, 'parcel')).hosts[0]?.rows).toMatchObject([{ child: false, startedBy: 'tide' }])
})

test('a host’s terminals stand with it, live only once it has listed them, and are found by what runs, their folder or their host', () => {
  const terminal = (id: number, running: string[], folder: string): HostTerminal =>
    ({ id, folder, shell: '/bin/zsh', title: null, running, startedAtMs: id, openedBy: null, exited: false })
  const list = [terminal(1, ['vim'], '/work/site'), terminal(2, [], '/work/api')]
  const now = (current: boolean) => [
    { host: host('studio'), state: ONLINE, sessions: { asOf: 1, current: true, list: [session(1)] }, terminals: { list, current }, panels: NO_PANELS },
    { host: host('attic'), state: ONLINE, sessions: { asOf: 1, current: true, list: [] }, terminals: NONE, panels: NO_PANELS }
  ]
  const live = (current: boolean) => homeOf(now(current)).hosts[0]?.terminals.map(({ terminal, live }) => [terminal.id, live])
  expect(live(true)).toEqual([[1, true], [2, true]])
  expect(live(false)).toEqual([[1, false], [2, false]])
  const found = (typed: string) => finding(now(true), typed).map(({ sessions, terminals }) => [sessions.list.length, terminals.list.map(({ id }) => id)])
  expect(found('vim site')).toEqual([[0, [1]]])
  expect(found('zsh')).toEqual([[0, [2]]])
  expect(found('studio')).toEqual([[1, [1, 2]]])
})

test('a terminal whose program needs the user stands first and is counted, while its host says so', () => {
  const report = { activity: 'waiting', waitingFor: 'permission prompt', message: null, sinceMs: 1 } as const
  const terminal = (id: number, more: Partial<HostTerminal> = {}): HostTerminal =>
    ({ id, folder: '/work', shell: '/bin/zsh', title: null, running: ['node'], startedAtMs: id, openedBy: null, exited: false, ...more })
  const list = [
    terminal(1, { report }),
    terminal(2, { report: { ...report, activity: 'busy', progress: 40 } }),
    terminal(3, { report, exited: true }),
    terminal(4)
  ]
  const now = (current: boolean) => [
    { host: host('studio'), state: ONLINE, sessions: { asOf: 1, current: true, list: [session(1, { state: 'waiting' })] }, terminals: { list, current }, panels: NO_PANELS }
  ]
  const home = homeOf(now(true))
  expect(home.terminalsNeedYou.map(({ terminal }) => terminal.id)).toEqual([1])
  expect(home.hosts[0]?.terminals.map(({ terminal }) => terminal.id)).toEqual([2, 3, 4])
  expect(needingYou(now(true))).toBe(2)
  expect(needingYou(now(false))).toBe(1)
})

test('a row has a command answered only where it shows all of it', () => {
  const asks = (text: string, more: object = {}) =>
    commandInRow({ id: 'p', action: 'run', tool: 'Bash', text, answers: ['allowOnce', 'deny'], ...more })
  expect(asks('pnpm build')).toBe('pnpm build')
  expect(asks('one\ntwo\nthree\nfour')).not.toBeNull()
  expect(asks('one\ntwo\nthree\nfour\nfive')).toBeNull()
  expect(asks('x'.repeat(200))).not.toBeNull()
  expect(asks('x'.repeat(201))).toBeNull()
  expect(asks(' ')).toBeNull()
  expect(asks('src/a.ts', { action: 'edit' })).toBeNull()
  expect(asks('a tool', { action: 'other' })).toBeNull()
  expect(asks('pnpm build', { answers: [] })).toBeNull()
  expect(commandInRow(undefined)).toBeNull()
})

test('a time in a state is said in its largest unit', () => {
  const minute = 60_000
  expect([0, 1, 59, 60, 1_439, 1_440].map((minutes) => ago(0, minutes * minute))).toEqual(['now', '1m', '59m', '1h', '23h', '1d'])
  expect(ago(1_000, 0)).toBe('now')
})

test('a session that crashed needs the user, is counted and found, and is nowhere else', () => {
  const crashed = [session(2, { name: 'checkout', state: 'crashed', since: 30 })]
  const now = {
    host: host('studio'),
    state: ONLINE,
    sessions: { asOf: 1, current: true, list: [session(1, { state: 'waiting', since: 20 }), session(3)], crashed },
    terminals: NONE,
    panels: NO_PANELS
  }
  const home = homeOf([now])
  expect(home.needsYou.map(({ session }) => session.id)).toEqual([2, 1])
  expect(home.hosts[0]?.rows.map(({ session }) => session.id)).toEqual([3])
  expect(needingYou([now])).toBe(2)
  expect(homeOf(finding([now], 'checkout')).needsYou.map(({ session }) => session.id)).toEqual([2])
  expect(homeOf(finding([now], 'session')).needsYou.map(({ session }) => session.id)).toEqual([1])
})
