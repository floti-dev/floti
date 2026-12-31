import { expect, test } from 'vitest'
import type {
  AgentFields,
  AgentSummary,
  BackendDescriptor,
  Profile,
  Welcome
} from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { HOST, settle } from '../runtime/testkit'
import { type HostRuntime, type HostSession, type HostState, RequestFailed } from '../runtime/types'
import { type Choices, followChoices, lookForFolders, readChoices, placeOf, searchFolders, shortPath } from './choices'
import { choose, chooseOfProgram, type Draft, gridFor, hostToStartOn, planOf, requestOf, shellOf, terminalRequestOf } from './draft'
import { endingOf, listed } from './ending'
import { whyAway, whyFailed, whyNotStarted } from './reasons'

const backend = (id: string, more: Partial<BackendDescriptor> = {}) =>
  ({ id, name: id, features: ['run', 'resume'], models: [], efforts: [], modelEfforts: {}, auto: false, ...more }) as BackendDescriptor

const CLAUDE = backend('claude-code', {
  models: ['opus', 'haiku'],
  efforts: ['low', 'high'],
  modelEfforts: { haiku: [] },
  auto: true
})
const CODEX = backend('codex', { models: ['gpt'], efforts: ['medium'] })
const SHELL = backend('shell', { features: ['run'] })

const profile = (id: number, name: string, more: Partial<Profile> = {}) =>
  ({ id, name, root: `/profiles/${name}`, overlays: [], models: {}, efforts: {}, permissionMode: null, backend: null, pinnedOrder: null, ...more }) as unknown as Profile

const agent = (name: string, fields: Partial<AgentFields> = {}, more: Partial<AgentSummary> = {}) =>
  ({
    name,
    description: `${name} does it`,
    file: `/agents/${name}.md`,
    backends: ['claude-code', 'codex'],
    cannotRun: null,
    fields: { profile: null, models: {}, efforts: {}, permission: null, command: null, ...fields },
    ...more
  }) as AgentSummary

const role = (name: string, fields: Partial<AgentFields> = {}, more: Partial<AgentSummary> = {}) => {
  const runs = agent(name, fields, more)
  return { name, detail: runs.description, runs }
}

const folder = (path: string) => ({ path, name: path.split('/').at(-1) ?? path, isProject: true })

const CHOICES: Choices = {
  folders: [folder('/home/dev/api'), folder('/home/dev/site')],
  roles: [],
  profiles: [],
  programs: [CLAUDE, CODEX],
  startsOn: 'claude-code',
  shells: [],
  shell: null,
  home: '/home/dev'
}

/** A host that answers each channel with what it is given here, and refuses any other. */
function answering(answers: Record<string, unknown>): Pick<HostRuntime, 'request'> {
  const request = async (channel: string) => {
    if (!(channel in answers)) throw new RequestFailed('refused', 'failed', `no ${channel}`)
    return answers[channel]
  }
  return { request: request as HostRuntime['request'] }
}

const welcome = (backends: BackendDescriptor[]) => ({ backends }) as unknown as Welcome
const LISTING = { agents: [], bad: [], installed: [CLAUDE, CODEX, SHELL], found: ['claude-code', 'shell'], startsOn: 'claude-code' }
const PROJECTS = [
  { path: '/work/Attic', name: 'Attic' },
  { path: '/work/site', name: 'site' },
  { path: '/work/api', name: 'api' }
]

test('a host offers its folders with those worked in last first, the programs it has and its roles', async () => {
  const choices = await readChoices(
    answering({
      'agents:list': {
        ...LISTING,
        agents: [
          agent('default', {}, { file: null }),
          agent('builder'),
          agent('lost', {}, { backends: [], cannotRun: 'Codex is not installed.' })
        ],
        bad: [{ name: 'broken', problems: [{ message: 'No description.' }] }]
      },
      'profile:list': [profile(1, 'work'), profile(2, 'pinned', { pinnedOrder: 0 })],
      'discovery:cached': PROJECTS,
      'history:projects': [{ project: '/WORK/site', lastAt: 5 }],
      'app:info': { home: '/home/dev' }
    }),
    welcome([])
  )
  expect(choices.folders.map(({ name }) => name)).toEqual(['site', 'api', 'Attic'])
  expect(choices.programs).toEqual([CLAUDE])
  expect(choices.roles.map(({ name, detail, runs }) => [name, detail, runs !== null])).toEqual([
    ['builder', 'builder does it', true],
    ['lost', 'Codex is not installed.', false],
    ['broken', 'No description.', false]
  ])
  expect(choices.profiles.map(({ name }) => name)).toEqual(['pinned', 'work'])
  expect(choices).toMatchObject({ startsOn: 'claude-code', home: '/home/dev' })
})

test('a host that lists no programs offers those of its welcome, and does without history and home', async () => {
  const host = answering({
    'agents:list': { agents: [], bad: [] },
    'profile:list': [],
    'discovery:cached': PROJECTS,
    'discovery:scan': { projects: PROJECTS.slice(0, 1) }
  })
  const choices = await readChoices(host, welcome([CODEX, SHELL]))
  expect(choices).toMatchObject({ programs: [CODEX], startsOn: null, home: null })
  expect(choices.folders.map(({ name }) => name)).toEqual(['api', 'Attic', 'site'])
  expect((await lookForFolders(host)).map(({ name }) => name)).toEqual(['Attic'])
})

test('a host that will not say what it has fails with its own words', async () => {
  await expect(readChoices(answering({}), welcome([]))).rejects.toMatchObject({ message: 'no agents:list' })
})

test('what a host offers is read again when it says its agents changed, until it is left', async () => {
  const answers: Record<string, unknown> = { 'agents:list': LISTING, 'profile:list': [], 'discovery:cached': [] }
  let changed = () => {}
  let followed = false
  const subscribe = ((channel: string, _key: null, listener: { event: () => void }) => {
    expect(channel).toBe('agents:changed')
    changed = listener.event
    followed = true
    return { unsubscribe: () => (followed = false) }
  }) as HostRuntime['subscribe']
  const told: (readonly string[])[] = []
  const stop = followChoices(
    { ...answering(answers), subscribe },
    welcome([]),
    (choices) => told.push(choices.programs.flatMap(({ models }) => models)),
    () => expect.unreachable()
  )
  await settle()
  expect(told).toEqual([['opus', 'haiku']])

  answers['agents:list'] = { ...LISTING, installed: [backend('claude-code', { models: ['read/later'] })] }
  changed()
  await settle()
  expect(told.at(-1)).toEqual(['read/later'])

  // A read under way as it is left is not told.
  changed()
  stop()
  await settle()
  expect(followed).toBe(false)
  expect(told).toHaveLength(2)
})

test('a search finds names before paths, and offers a whole path that is no project', () => {
  const choices = { ...CHOICES, folders: ['/home/dev/api/old', '/home/dev/my-api', '/home/dev/api'].map(folder) }
  const paths = (typed: string) => searchFolders(choices, typed).map(({ path }) => path)
  expect(paths(' API ')).toEqual(['/home/dev/api', '/home/dev/my-api', '/home/dev/api/old'])
  expect(paths('~/my')).toEqual(['/home/dev/my-api', '/home/dev/my'])
  expect(paths('/home/dev/API')).toEqual(['/home/dev/api/old', '/home/dev/api'])
  expect(searchFolders(choices, '/srv/new thing')).toEqual([{ path: '/srv/new thing', name: 'new thing', isProject: false }])
  expect(searchFolders(choices, 'C:\\new').at(-1)).toEqual({ path: 'C:\\new', name: 'new', isProject: false })
  expect(paths('nowhere')).toEqual([])
  expect(paths('')).toHaveLength(3)
})

test('a path in the home folder is shown from it', () => {
  expect(shortPath('/home/dev/api', '/home/dev')).toBe('~/api')
  expect(shortPath('c:\\Users\\Dev\\api', 'C:\\Users\\dev\\')).toBe('~\\api')
  expect(shortPath('/home/devon/api', '/home/dev')).toBe('/home/devon/api')
  expect(shortPath('/home/dev', '/home/dev')).toBe('~')
  expect(shortPath('/srv', null)).toBe('/srv')
})

test('a folder is placed by the one over it, or by its whole path where that does not end in its name', () => {
  expect(placeOf({ path: '/home/dev/code/api', name: 'api' }, '/home/dev')).toBe('~/code')
  expect(placeOf({ path: 'C:\\Users\\dev\\api', name: 'api' }, 'C:\\Users\\dev')).toBe('~')
  expect(placeOf({ path: '/srv', name: 'srv' }, null)).toBe('/')
  expect(placeOf({ path: '/home/dev/api', name: 'The API' }, '/home/dev')).toBe('~/api')
  expect(placeOf({ path: '/home/dev', name: 'dev' }, '/home/dev')).toBe('~')
})

test('with nothing chosen it is the folder worked in last, on the program the host starts on', () => {
  expect(planOf({}, { ...CHOICES, startsOn: 'codex' })).toMatchObject({
    folder: { name: 'api' },
    role: null,
    profile: null,
    program: { id: 'codex' },
    model: null,
    effort: null,
    mode: null
  })
})

test('a folder brings its profile: the one about the fewest folders, rooted there before one that adds it', () => {
  const profiles = [
    profile(1, 'wide', { root: '/home/dev/api', overlays: ['/a', '/b'] }),
    profile(2, 'over', { root: '/a', overlays: ['/home/dev/api'] }),
    profile(3, 'rooted', { root: '/home/dev/API', overlays: ['/a'], backend: 'codex', models: { Codex: 'gpt' }, permissionMode: 'plan' })
  ]
  const choices = { ...CHOICES, profiles }
  expect(planOf({}, choices)).toMatchObject({ profile: { id: 3 }, program: { id: 'codex' }, model: 'gpt', mode: 'plan' })
  expect(planOf({ profile: null }, choices)).toMatchObject({ profile: null, program: { id: 'claude-code' }, mode: null })
  expect(planOf({ profile: 9 }, choices).profile).toBeNull()
})

test('a role brings its programs, its profile and what it runs them with, over the profile’s', () => {
  const roles = [
    role('reviewer', { profile: 'Work', models: { codex: 'gpt' }, permission: 'plan' }, { backends: ['codex', 'claude-code'] })
  ]
  const profiles = [profile(1, 'work', { models: { codex: 'other', 'claude-code': 'opus' }, permissionMode: 'manual' })]
  const choices = { ...CHOICES, roles, profiles }
  const plan = planOf({ role: 'reviewer' }, choices)
  expect(plan).toMatchObject({ role: { name: 'reviewer' }, profile: { id: 1 }, program: { id: 'codex' }, model: 'gpt', mode: 'plan' })
  expect(plan.programs.map(({ id }) => id)).toEqual(['codex', 'claude-code'])
  expect(planOf({ role: 'reviewer', program: 'claude-code' }, choices)).toMatchObject({ model: 'opus', mode: 'plan' })
  expect(planOf({ role: 'gone' }, choices).role).toBeNull()
})

test('a role that is a command has nothing else to choose, and starts as one', () => {
  const plan = planOf({ role: 'tests', mode: 'plan' }, { ...CHOICES, roles: [role('tests', { command: 'pnpm test' })] })
  expect(plan).toMatchObject({ command: 'pnpm test', profile: null, program: null, mode: null })
  expect(requestOf(plan, folder('/w'), { cols: 50, rows: 40 })).toMatchObject({ backend: 'shell', agent: 'tests' })
})

test('a model and an effort hold on the program they were chosen for, and an effort only where the model has it', () => {
  const draft = chooseOfProgram({}, planOf({}, CHOICES), { model: 'opus' })
  const both = chooseOfProgram(draft, planOf(draft, CHOICES), { effort: 'high' })
  expect(planOf(both, CHOICES)).toMatchObject({ model: 'opus', effort: 'high' })
  expect(planOf({ ...both, program: 'codex' }, CHOICES)).toMatchObject({ model: null, effort: null })
  const other = chooseOfProgram({ ...both, program: 'codex' }, planOf({ ...both, program: 'codex' }, CHOICES), { effort: 'medium' })
  expect(other).toEqual({ program: 'codex', on: 'codex', effort: 'medium' })
  expect(planOf({ ...both, model: 'haiku' }, CHOICES)).toMatchObject({ model: 'haiku', effort: null, efforts: [] })
  // One the program does not list is kept whole, with the program's own levels.
  for (const model of ['ollama/qwen2.5-coder:7b', 'constructor']) {
    expect(planOf({ ...both, model }, CHOICES)).toMatchObject({ model, effort: 'high' })
    expect(requestOf(planOf({ ...both, model }, CHOICES), folder('/w'), { cols: 50, rows: 40 }).chosen).toEqual({ model, effort: 'high' })
  }
})

test('only a program that has it is offered Auto', () => {
  expect(planOf({ mode: 'auto' }, CHOICES).mode).toBe('auto')
  const codex = planOf({ mode: 'auto', program: 'codex' }, CHOICES)
  expect(codex.mode).toBeNull()
  expect(codex.modes).not.toContain('auto')
})

test('a choice drops what was chosen of what it brings', () => {
  const all: Draft = { folder: folder('/a'), role: 'r', profile: 1, program: 'codex', on: 'codex', model: 'gpt', effort: 'medium', mode: 'plan' }
  const { profile: _profile, ...noProfile } = all
  expect(choose(all, 'folder', folder('/b'))).toEqual({ ...noProfile, folder: folder('/b') })
  expect(choose(all, 'role', null)).toEqual({ folder: all.folder, role: null })
  expect(choose(all, 'profile', 2)).toEqual({ folder: all.folder, role: 'r', profile: 2 })
  expect(choose(all, 'program', 'claude-code')).toEqual({ folder: all.folder, role: 'r', profile: 1, program: 'claude-code' })
  expect(choose(all, 'mode', null)).toEqual({ ...all, mode: null })
})

test('the host is asked for what the sheet shows', () => {
  const typed = { ...folder('/srv/new'), isProject: false }
  const plan = planOf({ folder: typed, profile: 4, mode: 'plan' }, { ...CHOICES, profiles: [profile(4, 'work')] })
  expect(requestOf(plan, typed, { cols: 53, rows: 44 })).toEqual({
    cwd: '/srv/new',
    projectPath: null,
    name: null,
    profileId: 4,
    permissionMode: 'plan',
    resume: null,
    backend: 'claude-code',
    chosen: { model: null, effort: null },
    cols: 53,
    rows: 44
  })
})

test('a terminal is started at the size of the phone, within reason', () => {
  expect(gridFor(411, 890)).toEqual({ cols: 53, rows: 46 })
  expect(gridFor(200, 300)).toEqual({ cols: 40, rows: 24 })
  expect(gridFor(2000, 2000)).toEqual({ cols: 120, rows: 60 })
})

const ONLINE = { state: 'online' } as HostState
const AWAY: HostState = { state: 'offline', problem: { kind: 'noHostRunning' }, retries: true }

test('the sheet opens on the host started on last, of those that are there', () => {
  const on = (id: string, state: HostState) => ({ host: { ...HOST, id }, state })
  const last = new Map([
    ['b', { at: 2, draft: {} }],
    ['c', { at: 3, draft: {} }]
  ])
  expect(hostToStartOn([on('a', ONLINE), on('b', ONLINE), on('c', AWAY)], last)).toBe('b')
  expect(hostToStartOn([on('a', AWAY), on('b', AWAY), on('c', AWAY)], last)).toBe('c')
  expect(hostToStartOn([on('a', ONLINE), on('d', ONLINE)], last)).toBe('a')
  expect(hostToStartOn([], last)).toBeNull()
})

const session = (id: number, parentId: number | null, outlives = false) =>
  ({ id, name: `s${id}`, parentId, outlives }) as HostSession

test('what a session started ends with it, but for what was started to outlive it', () => {
  const sessions = [session(1, null), session(2, 1), session(3, 2), session(4, 1, true), session(5, 4), session(6, null)]
  const { ends, outlives } = endingOf(sessions, 1)
  expect(ends.map(({ id }) => id)).toEqual([2, 3])
  expect(outlives.map(({ id }) => id)).toEqual([4])
  expect(endingOf(sessions, 6)).toEqual({ ends: [], outlives: [] })
  // Ids of a host that lost count are no reason to hang.
  expect(endingOf([session(1, 2), session(2, 1)], 1).ends.map(({ id }) => id)).toEqual([2])
})

test('names are listed as they are said', () => {
  expect([listed([]), listed(['a']), listed(['a', 'b']), listed(['a', 'b', 'c'])]).toEqual(['', 'a', 'a and b', 'a, b and c'])
})

test('a host that is away says why, and one that refused is quoted', () => {
  expect(whyAway(ONLINE, HOST)).toBeNull()
  expect(whyAway(AWAY, HOST)).toBe('Floti isn’t running on studio.')
  expect(whyAway({ state: 'connecting', step: 'reaching', after: null }, HOST)).toBe('Connecting to studio…')
  expect(whyAway({ state: 'connecting', step: 'reaching', after: { kind: 'hostClosed' } }, HOST)).toBe('Reconnecting to studio…')
  expect(whyFailed(new RequestFailed('refused', 'failed', 'There is no folder /srv.'), HOST)).toBe('There is no folder /srv.')
  expect(whyFailed(new RequestFailed('offline', null, 'closed'), HOST)).toBe('Lost the connection to studio.')
})

test('a terminal runs its host’s default shell until another is chosen, and one that is gone gives way to it', async () => {
  const [pwsh, bash] = [{ path: '/bin/pwsh', label: 'PowerShell' }, { path: '/bin/bash', label: 'Bash' }]
  const read = (terminalShell: string | null) =>
    readChoices(
      answering({
        'agents:list': LISTING,
        'profile:list': [],
        'discovery:cached': [],
        'pterm:shells': [pwsh, bash],
        'settings:read': { terminalShell }
      }),
      welcome([])
    )
  expect(shellOf({}, await read(null))).toBe(pwsh)
  expect(shellOf({}, await read('/BIN/bash'))).toBe(bash)
  expect(shellOf({}, await read('C:\\tools\\nu.exe'))).toEqual({ path: 'C:\\tools\\nu.exe', label: 'nu' })
  const choices = await read(null)
  expect(shellOf({ shell: '/bin/bash' }, choices)).toBe(bash)
  expect(shellOf({ shell: '/bin/fish' }, choices)).toBe(pwsh)
  // One of its own, and not the one a computer may be typing in.
  expect(terminalRequestOf(folder('/work/api'), bash, { cols: 50, rows: 40 })).toEqual({
    path: '/work/api',
    shell: '/bin/bash',
    separate: true,
    cols: 50,
    rows: 40
  })
  // Where the host says nothing of shells, it chooses.
  expect(shellOf({}, CHOICES)).toBeNull()
})

test('a start whose answer was lost says that it may have started', () => {
  expect(whyNotStarted(new RequestFailed('offline', null, 'closed'), HOST)).toBe(
    'Lost the connection to studio. The session may have started.'
  )
  expect(whyNotStarted(new RequestFailed('refused', 'failed', 'There is no folder /srv.'), HOST)).toBe('There is no folder /srv.')
})
