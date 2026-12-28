import { describe, expect, it } from 'vitest'
import {
  EMPTY_ARRANGEMENT,
  focusPanel,
  openPanel,
  paneId,
  sessionRef,
  tiledPanels,
  type PanelRef,
  type SessionPrompt,
  type SessionRecord
} from '@floti/core/types'
import { movedToward, panelAfter } from './panelMoves'
import { pageHead, type PageFacts } from './pageHead'
import { panelSubject, type PanelFacts } from './panelSubject'
import { askedFor, childCapsule, lostSubject, sessionSubject, type SessionNow } from './sessionSubject'

const record = (more: Partial<SessionRecord> = {}): SessionRecord =>
  ({ id: 1, name: 'editor', status: 'running', backend: 'codex', branch: 'main', cwd: '/work', ...more }) as SessionRecord
const now = (more: Partial<SessionNow> = {}): SessionNow => ({ state: 'busy', since: null, message: null, ...more })
const place = { name: 'Clip editor', project: 'floti', host: null }

describe('a session’s header', () => {
  it('says what runs in it and where', () => {
    expect(sessionSubject(record({ agent: 'reviewer' }), now(), { ...place, host: 'build-box' })).toEqual({
      name: 'Clip editor',
      icon: { kind: 'session', backend: 'codex' },
      state: 'busy',
      owner: null,
      facts: [],
      details: ['Codex', 'floti', 'main', 'reviewer', 'build-box']
    })
  })

  it('says whose a child is, and that a command is one', () => {
    const child = record({ parentId: 9, parentName: 'lead' })
    expect(sessionSubject(child, now({ message: 'No network' }), place)).toMatchObject({ owner: 'lead', facts: ['No network'], details: ['Child session', 'floti'] })
    expect(sessionSubject({ ...child, command: 'pnpm test' }, now(), place)).toMatchObject({ icon: { kind: 'command' }, owner: 'lead', details: ['Command', 'floti'] })
  })

  it('says a session the restore offer has by its name and project', () => {
    expect(lostSubject({ name: 'cove-web' }, 'floti')).toMatchObject({ name: 'cove-web', state: 'lost', details: ['floti'] })
  })

  it('says a session its host lost is lost', () => {
    expect(sessionSubject(record({ status: 'lost' }), now(), place).state).toBe('lost')
  })
})

describe('a child’s capsule', () => {
  it('says what it reported, or how far it is, and for how long', () => {
    expect(childCapsule(record(), now({ since: 0, progress: 40 }), 'worker', 180_000)).toEqual({
      name: 'worker',
      backend: 'codex',
      state: 'busy',
      doing: '40%',
      age: '3m'
    })
    expect(childCapsule(record(), now({ message: 'No network', progress: 40 }), 'worker', 0)).toMatchObject({ doing: 'No network', age: null })
  })

  it('asks what a prompt asks: a command as it is, an edit by its file, and a tool only where it can be answered', () => {
    const prompt = (more: object): SessionPrompt => ({ id: 'p', tool: 'WebFetch', text: '', answers: [], ...more }) as unknown as SessionPrompt
    expect(askedFor(prompt({ action: 'run', text: 'pnpm  test\n --run' }))).toEqual({ text: 'pnpm test --run', isCommand: true })
    expect(askedFor(prompt({ action: 'edit', text: '/work/src/a.ts' }))).toEqual({ text: 'Edit a.ts', isCommand: false })
    expect(askedFor(prompt({ action: 'edit', text: 'a', edits: [{}, {}] }))).toEqual({ text: 'Edit 2 files', isCommand: false })
    expect(askedFor(prompt({ action: 'other' }))).toBeNull()
    expect(askedFor(prompt({ action: 'other', answers: ['deny'] }))).toEqual({ text: 'Use WebFetch', isCommand: false })
  })
})

describe('what a panel’s header says', () => {
  const facts: PanelFacts = {
    sessionOf: ({ id }) => (id === 1 ? sessionSubject(record(), now(), place) : undefined),
    hostName: () => 'build-box',
    projectOf: () => 'floti',
    projectAt: (_, path) => (path === '/work' ? { name: 'floti', kind: 'repo' } : undefined),
    terminalOf: () => undefined,
    artifactOf: () => ({ title: 'Costs' }),
    isPublic: ({ artifact }) => artifact === 'open',
    pluginOf: (_, id) => (id === 'notes' ? { name: 'Notes', icon: null, tabs: { board: { title: 'Board' } } } : undefined),
    pageOf: (page) => ({
      title: '',
      url: page === 1 ? 'http://localhost:3000/' : '',
      icon: null,
      sharedWith: page === 1 ? null : { name: 'api' }
    }),
    isUnsaved: ({ path }) => path.endsWith('b.ts'),
    loosePathOf: ({ path }) => (path.startsWith('/etc') ? path : null),
    changesOf: ({ path }) => (path.endsWith('b.ts') ? '2 changed' : null)
  }
  const said = (ref: PanelRef, maker = 1) => {
    const subject = panelSubject(ref, sessionRef(maker), facts)
    return subject && [subject.name, subject.owner, ...subject.facts]
  }

  it.each<[PanelRef, unknown[]]>([
    [{ kind: 'file', root: '/work', path: '/work/src/b.ts' }, ['b.ts', 'Clip editor', 'Not saved', 'floti', 'src', '2 changed']],
    [{ kind: 'file', root: 'C:\\work', path: 'C:\\work\\a.ts', host: 'h' }, ['a.ts', 'Clip editor', 'floti', 'build-box']],
    [{ kind: 'file', root: '/etc', path: '/etc/hosts' }, ['hosts', 'Clip editor', '/etc/hosts']],
    [{ kind: 'artifact', artifact: 'x' }, ['Costs', 'Clip editor', 'Artifact']],
    [{ kind: 'project', path: '/work', host: 'h' }, ['floti', 'Clip editor', 'build-box', '/work']],
    [{ kind: 'settings' }, ['Settings', 'Clip editor']],
    [{ kind: 'browser', page: 1 }, ['http://localhost:3000/', 'Clip editor', 'Web page']],
    [{ kind: 'browser', page: 2 }, ['New page', 'Clip editor', 'Web page', 'Shared with api']],
    [{ kind: 'browser' }, ['Browser', 'Clip editor', 'Web page']],
    [{ kind: 'plugin', plugin: 'notes', tab: 'board', params: {}, title: null }, ['Board', 'Clip editor', 'Notes']]
  ])('names a panel and whose it is: %o', (ref, expected) => {
    expect(said(ref)).toEqual(expected)
  })

  it('says that an artifact is public, and nothing of one that is not', () => {
    const isPublic = (artifact: string) => panelSubject({ kind: 'artifact', artifact }, null, facts)?.isPublic
    expect([isPublic('open'), isPublic('x')]).toEqual([true, undefined])
  })

  it('says what tells two of one name apart', () => {
    const apart = (ref: PanelRef) => panelSubject(ref, sessionRef(1), facts)?.apart
    expect(apart({ kind: 'project', path: '/work' })).toBe('project')
    expect(apart({ kind: 'plugin', plugin: 'notes', tab: 'board', params: {}, title: null })).toBe('Notes page')
    expect(apart({ kind: 'file', root: '/work', path: '/work/a.ts' })).toBeUndefined()
  })

  it('names no owner that is gone, and nothing of a plugin the window has not', () => {
    expect(said({ kind: 'artifact', artifact: 'x' }, 5)).toEqual(['Costs', null, 'Artifact'])
    expect(said({ kind: 'plugin', plugin: 'gone', tab: 'a', params: {}, title: null })).toBeUndefined()
  })
})

describe('what a page’s header says', () => {
  const facts: PageFacts = {
    hostName: () => 'build-box',
    projectOf: (_, path) => (path === '/work' ? { name: 'floti', kind: 'repo' } : undefined),
    isBad: () => false,
    isUnsaved: (page) => page === 'agent:reviewer'
  }
  it('names it, and says where it is and that something in it is not saved', () => {
    const said = (ref: Parameters<typeof pageHead>[0]) => {
      const head = pageHead(ref, facts)
      return [head.name, ...head.facts]
    }
    expect(said({ kind: 'project', path: '/work', host: 'h' })).toEqual(['floti', 'build-box', '/work'])
    expect(said({ kind: 'project', path: '/gone' })).toEqual(['gone', '/gone'])
    expect(said({ kind: 'artifacts' })).toEqual(['Artifacts'])
    expect(said({ kind: 'agent', name: 'reviewer' })).toEqual(['reviewer', 'Role', 'Not saved'])
  })
})

describe('moving among panels', () => {
  const row = [1, 2, 3].reduce((all, id) => openPanel(all, sessionRef(id), { maker: null, keep: true }), EMPTY_ARRANGEMENT)
  const ids = tiledPanels(row).map(paneId)

  it('goes round in reading order', () => {
    const at = (id: string, step: 1 | -1) => panelAfter(focusPanel(row, id), step)
    expect([at(ids[0]!, 1), at(ids[2]!, 1), at(ids[0]!, -1)]).toEqual([ids[1], ids[0], ids[2]])
    expect(panelAfter(openPanel(EMPTY_ARRANGEMENT, sessionRef(1), { maker: null }), 1)).toBeNull()
  })

  it('puts a panel along a side where no other stands', () => {
    const moved = movedToward(row, sessionRef(3), 'left')
    expect(tiledPanels(moved)).toHaveLength(3)
    const all = ['left', 'left', 'left', 'left'].reduce((now) => movedToward(now, sessionRef(3), 'left'), row)
    expect(paneId(tiledPanels(all)[0]!)).toBe('session:3')
  })
})
