import { describe, expect, it } from 'vitest'
import {
  arrangementOf,
  closePanel,
  dockPanel,
  EMPTY_ARRANGEMENT,
  floatPanel,
  floatTab,
  focusedPanel,
  focusPanel,
  goBack,
  goForward,
  joinPanel,
  keepPanel,
  openPanel,
  paneId,
  panelsOf,
  placePanel,
  placeTab,
  resizePanels,
  setAside,
  sessionRef,
  tabsOf,
  zoomPanel,
  type Arrangement,
  type PanelRef,
  type PaneSplit
} from '@floti/core/types'
import { arrangementOnShow, groupKey, hold, NO_ARRANGEMENTS, NO_GROUPS, showChild, showGroup, showHeld, showSession, type Arrangements } from '../arrangements'
import { planned, pluginPage, type GroupHere, type Here, type Planned } from './plan'
import { stepsOf, type Step } from './steps'

const file = (path: string): PanelRef => ({ kind: 'file', root: '/work', path })
const [NOTES, MAIN] = [file('/work/notes.md'), file('/work/main.ts')]
const [notes, main] = [paneId(NOTES), paneId(MAIN)]
/** Session 1 with a file read after another in its reused spot. */
const READ = [MAIN, NOTES].reduce((now, ref) => openPanel(now, ref, { maker: sessionRef(1), focus: false }), arrangementOf(sessionRef(1)))
/** Session 1 with a file it opened in its reused spot and one that is kept, the keyboard in the session. */
const ONE = openPanel(openPanel(arrangementOf(sessionRef(1)), MAIN, { maker: sessionRef(1), focus: false, keep: true }), NOTES, {
  maker: sessionRef(1),
  focus: false,
  apart: true
})
/** The same with both in one panel, the notes in front. */
const TABS = openPanel(openPanel(arrangementOf(sessionRef(1)), MAIN, { maker: sessionRef(1), focus: false, keep: true }), NOTES, { maker: sessionRef(1), focus: false })
const RELEASE = openPanel(arrangementOf(sessionRef(2)), sessionRef(3), { focus: false, keep: true })
const GROUPS: GroupHere[] = [
  { id: 'g', name: 'Release', arrangement: RELEASE, threads: ['t2', 't3'] },
  { id: 'h', name: 'Docs', arrangement: EMPTY_ARRANGEMENT, threads: [] }
]
const held = (window: Arrangements, session: number, arrangement: Arrangement): Arrangements =>
  hold(window, `session:${String(session)}`, { session: sessionRef(session), host: 'local', arrangement })

/** Session 1 on show and calling; sessions 1 to 5 are there, 5 started by 4. */
const HERE: Here = {
  host: 'local',
  line: [sessionRef(1)],
  window: showHeld(held(NO_ARRANGEMENTS, 1, ONE), 'session:1'),
  groups: GROUPS,
  session: (id) =>
    id > 5 ? undefined : { name: `s${String(id)}`, thread: `t${String(id)}`, line: id === 5 ? [sessionRef(5), sessionRef(4)] : [sessionRef(id)] },
  known: NO_GROUPS,
  kin: { parentOf: ({ id }) => (id === 5 ? sessionRef(4) : null), leftOf: () => undefined },
  sessionNames: ['s1', 's2', 's3', 's4'],
  hasArtifact: (id) => id === 'plan',
  hasPage: () => false,
  terminalFor: () => 9,
  pluginPage: (named) =>
    pluginPage('local', named, (id) =>
      id === 'one' ? { name: 'One', tabs: { main: { title: 'Main', url: '' } }, pageStrip: true } : id === 'two' ? { name: 'Two', tabs: { a: { title: 'A', url: '' }, b: { title: 'B', url: '' } }, pageStrip: false } : undefined
    ),
  inFront: null,
  noPages: null,
  reach: { browserReach: 'web', browserMcpLocalOnly: false },
  numberOf: (id) => id.length
}
const withOne = (arrangement: Arrangement, more: Partial<Here> = {}): Here => ({
  ...HERE,
  window: showHeld(held(NO_ARRANGEMENTS, 1, arrangement), 'session:1'),
  ...more
})

const done = (steps: Step[], here = HERE): Planned => {
  const plan = planned(steps, here)
  if (typeof plan === 'string') throw new Error(plan)
  return plan
}
const at = (plan: Planned, key = 'session:1'): Arrangement => plan.window.all.get(key)!.arrangement
/** What a user sees of an arrangement: the panels, where each stands and what is known of it. */
const seen = ({ tiled, floating, aside, zoomed, marks }: Arrangement): unknown => {
  const named = JSON.stringify(tiled.root).replace(/"place":(\d+)/g, (_, id) => paneId(tiled.places.find((place) => place.id === Number(id))!.ref))
  const root = named.replace(/\d\.\d+/g, (share) => Number(share).toFixed(4))
  return [root, floating, aside, zoomed, marks]
}
const focusOf = (arrangement: Arrangement): string => paneId(focusedPanel(arrangement)!)

describe('a step on panels', () => {
  const row = (arrangement: Arrangement): number[] => (arrangement.tiled.root as PaneSplit).sizes.map(Number)
  it.each<[string, Step, (now: Arrangement) => Arrangement, Arrangement?]>([
    ['opens a file', { do: 'open', file: '/work/new.ts', root: '/work' }, (now) => openPanel(now, file('/work/new.ts'), { maker: sessionRef(1), focus: false, keep: true })],
    [
      'opens a file on a side of a panel',
      { do: 'open', file: '/work/new.ts', root: '/work', beside: main, side: 'top' },
      (now) => placePanel(now, file('/work/new.ts'), main, 'top', sessionRef(1))
    ],
    ['opens another’s child beside its own', { do: 'open', panel: 'session:5' }, (now) => openPanel(now, sessionRef(5), { maker: sessionRef(1), focus: false, keep: true })],
    ['opens an artifact', { do: 'open', artifact: 'plan' }, (now) => openPanel(now, { kind: 'artifact', artifact: 'plan' }, { maker: sessionRef(1), focus: false, keep: true })],
    ['opens a terminal', { do: 'open', terminal: '/work' }, (now) => openPanel(now, { kind: 'terminal', id: 9, path: '/work' }, { maker: sessionRef(1), focus: false, keep: true })],
    [
      'opens a plugin’s only page',
      { do: 'open', plugin: 'one' },
      (now) => openPanel(now, { kind: 'plugin', plugin: 'one', tab: 'main', params: {}, title: null }, { maker: sessionRef(1), focus: false, keep: true, strip: true })
    ],
    [
      'opens one page of a plugin',
      { do: 'open', plugin: 'two/b' },
      (now) => openPanel(now, { kind: 'plugin', plugin: 'two', tab: 'b', params: {}, title: null }, { maker: sessionRef(1), focus: false, keep: true })
    ],
    ['moves one', { do: 'move', panel: notes, side: 'left' }, (now) => placePanel(now, NOTES, null, 'left')],
    ['moves one beside another', { do: 'move', panel: notes, beside: 'session:1', side: 'bottom' }, (now) => placePanel(now, NOTES, 'session:1', 'bottom')],
    ['sizes one', { do: 'size', panel: 'session:1', width: 0.7 }, (now) => resizePanels(now, [], [0.7, 0.3])],
    ['zooms the one in focus', { do: 'zoom', panel: 'session:1' }, (now) => zoomPanel(now, 'session:1')],
    ['ends a zoom', { do: 'unzoom' }, (now) => zoomPanel(now, 'session:1'), zoomPanel(ONE, 'session:1')],
    ['minimizes one', { do: 'minimize', panel: main }, (now) => setAside(now, main)],
    ['restores one', { do: 'restore', panel: main }, (now) => focusPanel(focusPanel(now, main), 'session:1'), setAside(ONE, main)],
    ['gives one a window', { do: 'float', panel: main }, (now) => floatPanel(now, main)],
    ['docks one', { do: 'dock', panel: main }, (now) => dockPanel(now, main), floatPanel(ONE, main)],
    ['keeps one', { do: 'keep', panel: notes }, (now) => keepPanel(now, notes)],
    ['goes back in one', { do: 'back', panel: notes }, (now) => goBack(now, notes), READ],
    ['goes forward in one', { do: 'forward', panel: main }, (now) => goForward(now, main), goBack(READ, notes)],
    ['opens a file as a tab', { do: 'open', file: '/work/new.ts', root: '/work', into: main }, (now) => focusPanel(openPanel(now, file('/work/new.ts'), { maker: sessionRef(1), into: main }), 'session:1')],
    ['makes a tab of one', { do: 'move', panel: notes, into: main }, (now) => focusPanel(joinPanel(now, notes, main), 'session:1')],
    ['moves one with its tabs', { do: 'move', panel: notes, side: 'left' }, (now) => focusPanel(placePanel(now, NOTES, null, 'left'), 'session:1'), TABS],
    ['moves a tab out alone', { do: 'move', panel: notes, side: 'left', alone: true }, (now) => focusPanel(placeTab(now, NOTES, null, 'left'), 'session:1'), TABS],
    ['gives a tab behind a window', { do: 'float', panel: main }, (now) => floatTab(now, main), TABS],
    ['closes the tab in front', { do: 'close', panel: notes }, (now) => closePanel(now, notes), TABS],
    ['closes one', { do: 'close', panel: main }, (now) => closePanel(now, main)]
  ])('%s as the user does, with the keyboard where it was', (_, step, users, from = ONE) => {
    const now = at(done([step], withOne(from)))
    expect(seen(now)).toEqual(seen(users(from)))
    expect(seen(now)).not.toEqual(seen(from))
    expect(focusOf(now)).toBe('session:1')
  })

  it('minimizes neither the only panel, nor the one the user is in, and restores only what is minimized', () => {
    expect(planned([{ do: 'minimize', panel: 'session:1' }], HERE)).toContain('it would lose it')
    expect(planned([{ do: 'minimize', panel: 'session:1' }], withOne(arrangementOf(sessionRef(1))))).toContain('the only panel')
    expect(planned([{ do: 'restore', panel: main }], HERE)).toContain('is not minimized')
    expect(planned([{ do: 'zoom', panel: main }], withOne(setAside(ONE, main)))).toContain('restore it first')
    expect(done([{ do: 'minimize', panel: main }], withOne(setAside(ONE, main))).said).toEqual([])
  })

  it('sizes a panel in a stack by its share of the whole room', () => {
    const now = at(done([{ do: 'size', panel: notes, height: 0.25, width: 0.4 }]))
    expect(row(now).map((share) => share.toFixed(2))).toEqual(['0.60', '0.40'])
    expect(JSON.stringify(now.tiled.root)).toContain('[0.75,0.25]')
  })

  it('opens a web page by the browser’s rules and an agent’s', () => {
    const open = (address: string, more: Partial<Here> = {}): Planned | string => planned([{ do: 'open', address }], { ...HERE, ...more })
    const reach = { browserReach: 'web', browserMcpLocalOnly: true } as const
    expect(open('https://example.com/a')).toMatchObject({ pages: [{ step: 0, url: 'https://example.com/a' }] })
    expect(open('file:///etc/hosts')).toContain('only http and https')
    expect(open('https://example.com', { reach })).toContain('Localhost only')
    expect(open('http://localhost:3000', { reach })).toMatchObject({ pages: [{ url: 'http://localhost:3000/' }] })
    expect(open('http://localhost:3000', { noPages: 'The browser is off.' })).toContain('The browser is off')
  })

  it('opens a web page again to go back to it, by the same rules, and says no address in a refusal', () => {
    const page: PanelRef = { kind: 'browser', page: 3, address: 'https://example.com/secret' }
    const read = [page, NOTES].reduce((now, ref) => openPanel(now, ref, { maker: sessionRef(1), focus: false }), arrangementOf(sessionRef(1)))
    const back = (more: Partial<Here> = {}): Planned | string => planned([{ do: 'back', panel: notes }], withOne(read, more))
    expect(back()).toMatchObject({ pages: [{ step: 0, url: 'https://example.com/secret' }] })
    expect(back({ hasPage: () => true })).toMatchObject({ pages: [] })
    const refusal = back({ reach: { browserReach: 'web', browserMcpLocalOnly: true } })
    expect(refusal).toContain('a web page was there')
    expect(refusal).not.toContain('secret')
  })

  it('goes nowhere in a session, at the end of a trail, or in the panel the user is in', () => {
    expect(planned([{ do: 'back', panel: 'session:1' }], HERE)).toContain('no way back or forward')
    expect(planned([{ do: 'forward', panel: notes }], withOne(READ))).toContain('nothing to go forward to')
    expect(planned([{ do: 'back', panel: notes }], withOne(focusPanel(READ, notes)))).toContain('the user is in that panel')
  })

  it('makes no tab of a session, nor in one, and none of a panel in itself', () => {
    expect(planned([{ do: 'move', panel: 'session:1', into: main }], HERE)).toContain('never tabs')
    expect(planned([{ do: 'open', panel: 'session:3', into: main }], HERE)).toContain('never tabs')
    expect(planned([{ do: 'move', panel: main, into: 'session:1' }], HERE)).toContain('never tabs')
    expect(planned([{ do: 'move', panel: main, into: notes }], withOne(TABS))).toContain('a tab there already')
  })

  it('opens a tab in a panel that the call opened in a group', () => {
    const now = planned([{ do: 'open', file: '/work/new.ts', root: '/work', group: 'g', ref: 'new' }, { do: 'open', file: '/work/more.ts', root: '/work', into: 'new' }], HERE) as Planned
    expect(typeof now === 'string' ? now : tabsOf(at(now, groupKey('local', 'g')), paneId(file('/work/more.ts')))).toHaveLength(2)
  })

  it('shows a tab that is behind another', () => {
    expect(focusOf(arrangementOnShow(done([{ do: 'show', panel: main }], withOne(TABS)).window))).toBe(main)
    const away = done([{ do: 'show', panel: main }], withOne(floatPanel(TABS, notes)))
    expect(away.raise).toBe(main)
    expect(at(away).floating.map(({ ref }) => paneId(ref))).toEqual([main])
  })

  it('is about another session or a group when it names one, which stays off show', () => {
    const plan = done([
      { do: 'open', session: 4, file: '/work/new.ts', root: '/work' },
      { do: 'move', group: 'g', panel: 'session:3', side: 'left' }
    ])
    expect(panelsOf(at(plan, 'session:4')).map(paneId)).toEqual(['session:4', paneId(file('/work/new.ts'))])
    expect(panelsOf(at(plan, groupKey('local', 'g'))).map(paneId)).toEqual(['session:3', 'session:2'])
    expect([...plan.held.keys()]).toEqual(['session:4', groupKey('local', 'g')])
    expect(plan.window.shown).toBe('session:1')
  })
})

describe('a step on groups', () => {
  it('makes one with its sessions and lets later steps name it and what they opened', () => {
    const plan = done([
      { do: 'group_make', name: 'Checks', sessions: [1, 2, 3], ref: 'checks' },
      { do: 'move', group: 'checks', panel: 'session:3', side: 'right' },
      { do: 'open', group: 'checks', file: '/work/new.ts', root: '/work', ref: 'new' },
      { do: 'size', panel: 'new', height: 0.3 }
    ])
    expect(plan.groups.at(-1)).toMatchObject({ name: 'Checks', madeBy: 0, joined: [1, 2, 3] })
    const ids = panelsOf(at(plan, groupKey('local', plan.groups.at(-1)!.id))).map(paneId)
    // Its three, the new file, and what session 1 has open.
    expect(ids).toHaveLength(6)
    expect(plan.window.shown).toBe('session:1')
  })

  it('names, orders, removes, fills and empties them', () => {
    const plan = done([
      { do: 'group_rename', group: 'h', name: 'Manual' },
      { do: 'group_order', groups: ['h'] },
      { do: 'group_take_out', group: 'g', sessions: [3] },
      { do: 'group_add', group: 'h', sessions: [3] }
    ])
    expect(plan.groups.map(({ id, name }) => [id, name])).toEqual([['h', 'Manual'], ['g', 'Release']])
    expect(seen(at(plan, groupKey('local', 'g')))).toEqual(seen(closePanel(RELEASE, 'session:3')))
    expect(panelsOf(at(plan, groupKey('local', 'h'))).map(paneId)).toEqual(['session:3'])
    expect(plan.groups[0]!.joined).toEqual([3])
    expect(done([{ do: 'group_remove', group: 'g' }]).groups.map(({ id }) => id)).toEqual(['h'])
  })
})

describe('two sessions that stand for themselves', () => {
  it('are a group once one is opened beside the other, which later steps of the call are about', () => {
    const plan = done([{ do: 'open', panel: 'session:3', side: 'right' }, { do: 'move', panel: main, side: 'left' }], withOne(zoomPanel(ONE, 'session:1')))
    const made = plan.groups.at(-1)!
    expect(made).toMatchObject({ name: 's1, s3', madeBy: 0, joined: [1, 3] })
    expect(plan.window.shown).toBe(groupKey('local', made.id))
    const now = arrangementOnShow(plan.window)
    // A zoomed panel stays zoomed while others are opened and moved.
    expect([now.zoomed, focusOf(now)]).toEqual(['session:1', 'session:1'])
    expect(panelsOf(now)).toHaveLength(4)
    expect(panelsOf(at(plan)).map(paneId)).toEqual(['session:1', main, notes])
  })

  it('are no group once one is taken out of theirs, but one named by a person stays', () => {
    const named = (name: string): Planned => done([{ do: 'group_take_out', group: 'g', sessions: [3] }], { ...HERE, groups: [{ ...GROUPS[0]!, name }] })
    expect(named('s2, s3')).toMatchObject({ groups: [], parted: [{ id: 'g' }] })
    expect(panelsOf(at(named('s2, s3'), 'session:2')).map(paneId)).toEqual(['session:2'])
    expect(named('Release')).toMatchObject({ groups: [{ id: 'g' }], parted: [] })
  })

  it('stay a group while a third that ended is listed in it', () => {
    const group = { ...GROUPS[0]!, name: 's2, s3', threads: ['t2', 't3', 't9'] }
    expect(done([{ do: 'group_take_out', group: 'g', sessions: [3] }], { ...HERE, groups: [group] })).toMatchObject({ groups: [{ id: 'g' }], parted: [] })
  })

  it('have what is closed in their group closed in what each has of its own, which Undo knows of', () => {
    const own = openPanel(arrangementOf(sessionRef(2)), MAIN, { maker: sessionRef(2), keep: true })
    const both = openPanel(RELEASE, MAIN, { maker: sessionRef(3), focus: false, keep: true })
    const here: Here = { ...HERE, groups: [{ ...GROUPS[0]!, arrangement: both }], kin: { ...HERE.kin, leftOf: ({ id }) => (id === 2 ? own : undefined) } }
    const plan = done([{ do: 'close', panel: main, group: 'g' }], here)
    for (const key of [groupKey('local', 'g'), 'session:2']) {
      expect(panelsOf(at(plan, key)).map(paneId)).not.toContain(main)
      expect(plan.keys).toContain(key)
    }
  })
})

describe('what the user looks at', () => {
  it('changes with show, as their own click changes it', () => {
    const { window } = HERE
    expect(done([{ do: 'show', session: 2 }]).window).toEqual(showSession(window, sessionRef(2)))
    expect(done([{ do: 'show', session: 5 }]).window).toEqual(showChild(window, sessionRef(5), sessionRef(4)))
    const group = done([{ do: 'show', group: 'g' }]).window
    expect(group.shown).toBe(showGroup(window, 'local', 'g', RELEASE, (same) => same).shown)
    expect(focusOf(arrangementOnShow(done([{ do: 'show', panel: main }]).window))).toBe(main)
    expect(done([{ do: 'show', panel: main }], withOne(floatPanel(ONE, main))).raise).toBe(main)
  })

  it.each<[string, Step, Here?]>([
    ['closes the panel they are in', { do: 'close', panel: 'session:1' }],
    ['floats it', { do: 'float', panel: 'session:1' }],
    ['zooms another', { do: 'zoom', panel: main }],
    ['closes one whose window they are in', { do: 'close', panel: main }, withOne(floatPanel(ONE, main), { inFront: main })],
    ['docks one whose window they are in', { do: 'dock', panel: main }, withOne(floatPanel(ONE, main), { inFront: main })],
    ['removes the group on show', { do: 'group_remove', group: 'g' }, { ...HERE, window: showGroup(HERE.window, 'local', 'g', RELEASE, (same) => same) }]
  ])('is not changed by a step that %s: it is refused', (_, step, here = HERE) => {
    expect(planned([step], here)).toMatch(/^Step 1 \(\w+\): .*(the user is in|on show)/)
  })

})

it.each<[Step, string]>([
  [{ do: 'group_add', group: 'x', sessions: [1] }, 'there is no group x'],
  [{ do: 'group_add', group: 'g', sessions: [9] }, 'there is no session 9'],
  [{ do: 'group_take_out', group: 'h', sessions: [1] }, 'session 1 is not in Docs'],
  [{ do: 'move', panel: 'file:/x', side: 'left' }, 'there is no panel file:/x'],
  [{ do: 'size', panel: 'session:1', height: 0.5 }, 'whole height'],
  [{ do: 'size', panel: 'session:1', width: 0.99 }, 'from 0.05 to 0.95'],
  [{ do: 'dock', panel: main }, 'in no window of its own'],
  [{ do: 'open', artifact: 'gone' }, 'there is no artifact gone'],
  [{ do: 'open', panel: 'file:/x' }, 'as session:12'],
  [{ do: 'open', plugin: 'gone' }, 'no plugin gone that is on'],
  [{ do: 'open', plugin: 'two' }, 'two/a, two/b'],
  [{ do: 'open', plugin: 'two/c' }, 'two/a, two/b']
])('refuses %j naming the step, and says why', (step, why) => {
  const plan = planned([{ do: 'keep', panel: notes }, step], HERE)
  expect(plan).toContain(`Step 2 (${step.do}): `)
  expect(plan).toContain(why)
})

it('refuses to give a window to a panel that has one from another arrangement', () => {
  const window = held(HERE.window, 4, floatPanel(openPanel(arrangementOf(sessionRef(4)), MAIN, { focus: false, keep: true }), main))
  expect(planned([{ do: 'float', panel: main }], { ...HERE, window })).toContain('in a window of its own already')
})

it('takes a plugin’s page by its number', () => {
  const page: PanelRef = { kind: 'plugin', plugin: 'board', tab: 'item', params: { token: 'abc' }, title: null }
  const from = openPanel(ONE, page, { focus: false, keep: true })
  expect(panelsOf(at(done([{ do: 'close', panel: `plugin-page:${String(paneId(page).length)}` }], withOne(from)))).map(paneId)).toEqual(['session:1', main, notes])
})

it('says which step is no step and why', () => {
  const problem = (...steps: unknown[]): unknown => stepsOf({ steps })
  expect(problem()).toContain('1 to 30')
  expect(problem(...Array.from({ length: 31 }, () => ({ do: 'unzoom' })))).toContain('1 to 30')
  expect(problem({ do: 'unzoom' }, { do: 'explode' })).toMatch(/^Step 2 \(explode\): do is one of group_make/)
  expect(problem({ do: 'zoom' })).toBe('Step 1 (zoom): it needs panel.')
  expect(problem({ do: 'zoom', panel: 'a', side: 'left' })).toBe('Step 1 (zoom): it does not take side.')
  expect(problem({ do: 'size', panel: 'a', width: 40 })).toContain('between 0 and 1')
  expect(problem({ do: 'size', panel: 'a' })).toContain('a width or a height')
  expect(problem({ do: 'open' })).toContain('it opens one thing')
  expect(problem({ do: 'open', address: 'https://a.example', artifact: 'b' })).toContain('it opens one thing')
  expect(problem({ do: 'show' })).toContain('a session, a group or a panel')
  expect(problem({ do: 'group_make', name: 'x'.repeat(61) })).toContain('at most 60')
  expect(problem({ do: 'group_make', name: ' Release ' })).toEqual([{ do: 'group_make', name: 'Release' }])
  expect(problem({ do: 'zoom', panel: 'a', group: 'g', session: 1 })).toContain('not both')
})

it('leaves the window it was given as it was', () => {
  const before = focusPanel(ONE, 'session:1')
  const here = withOne(before)
  const was = JSON.stringify([...here.window.all])
  planned([{ do: 'close', panel: main }, { do: 'group_make', name: 'A', sessions: [1] }, { do: 'show', session: 2 }], here)
  expect(JSON.stringify([...here.window.all])).toBe(was)
})
