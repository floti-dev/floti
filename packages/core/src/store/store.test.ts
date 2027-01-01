import { mkdtemp, rm } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import Database from 'better-sqlite3'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import {
  DEFAULT_SETTINGS,
  LOCAL_HOST_KEY,
  PINNED_PROJECTS_MAX,
  isProjectPinned,
  quitEndsSessions,
  sessionLabel,
  withProjectPinned,
  type AppSettings
} from '../types'
import { openStore, type Store } from './db'
import { knownMigrations, migrate } from './migrate'
import { MIGRATIONS } from './migrations.generated'
import { sessions } from './schema'
import { reconcileRunningSessions } from './sessions'
import {
  carryHostSettingsAgain,
  finishHostSettingsCarry,
  hostSettingsToCarry,
  readSettings,
  settleWalkthrough,
  validateSetting,
  writeSetting,
  writeSettings,
  SettingsValidationError
} from './settings'

/** A folder the rows name. Nothing is made there: the rows are only data. */
const dir = join(tmpdir(), 'floti-store')
let store: Store

// The rows are about the store, not the file it lives in, so they live in
// memory; the tests about the file make one (`withFile`).
beforeEach(() => {
  store = openStore({ file: ':memory:' })
})

afterEach(() => {
  store.close()
})

/**
 * Runs `test` against a store on a database file in a new temp folder, for
 * the tests about the file itself, and removes the folder afterwards. The
 * test may close the store and reopen the file.
 */
async function withFile(test: (file: string, onFile: Store) => void): Promise<void> {
  const folder = await mkdtemp(join(tmpdir(), 'floti-store-'))
  const file = join(folder, 'desktop.db')
  const onFile = openStore({ file })
  try {
    test(file, onFile)
  } finally {
    if (onFile.raw.open) onFile.close()
    await rm(folder, { recursive: true, force: true })
  }
}

describe('openStore', () => {
  it('creates the file and applies every migration', async () => {
    await withFile((file, onFile) => {
      expect(onFile.file).toBe(file)
      expect(existsSync(file)).toBe(true)
      expect(onFile.migrations.applied).toEqual(knownMigrations())
      expect(knownMigrations().length).toBeGreaterThan(0)
    })
  })

  it('applies every migration to a database in memory too', () => {
    expect(store.migrations.applied).toEqual(knownMigrations())
  })

  it('creates every declared table', () => {
    const names = store.raw
      .prepare("SELECT name FROM sqlite_master WHERE type='table'")
      .all()
      .map((r) => (r as { name: string }).name)

    expect(names).toEqual(
      expect.arrayContaining([
        'profiles',
        'projects',
        'config_snapshots',
        'app_settings',
        'sessions',
        'history_prompts',
        'history_sessions',
        'history_index'
      ])
    )
  })

  it('runs in WAL mode', async () => {
    await withFile((_file, onFile) => {
      const [mode] = onFile.raw.pragma('journal_mode') as Array<{ journal_mode: string }>
      expect(mode?.journal_mode).toBe('wal')
    })
  })

  it('is idempotent: reopening applies nothing and loses nothing', async () => {
    await withFile((file, onFile) => {
      writeSetting(onFile, 'theme', 'dark')
      onFile.close()

      const reopened = openStore({ file })
      try {
        expect(reopened.migrations.applied).toEqual([])
        expect(reopened.migrations.alreadyApplied).toEqual(knownMigrations())
        expect(readSettings(reopened).theme).toBe('dark')
      } finally {
        reopened.close()
      }
    })
  })

  it('S30: migrates a database that holds every earlier migration forward, adding the notices table and Remote Control columns and keeping its rows, commands and exit codes', () => {
    const last = '0022_concerned_gwen_stacy'
    const raw = new Database(':memory:')
    try {
      raw.exec('CREATE TABLE __floti_migrations (tag TEXT PRIMARY KEY, applied_at TEXT NOT NULL)')
      const upTo = MIGRATIONS.findIndex((migration) => migration.tag === last)
      expect(upTo).toBeGreaterThan(0)
      const earlier = MIGRATIONS.slice(0, upTo + 1)
      for (const migration of earlier) {
        for (const statement of migration.statements) raw.exec(statement)
        raw.prepare('INSERT INTO __floti_migrations (tag, applied_at) VALUES (?, ?)').run(migration.tag, '2026-11-01T00:00:00.000Z')
      }
      raw.exec(`
        INSERT INTO sessions (name, cwd, status, exit_code, command) VALUES ('tests', 'C:/work', 'exited', 2, 'pnpm test');
        INSERT INTO profiles (name, root) VALUES ('work', 'C:/work');
      `)
      const columns = (table: string): string[] =>
        (raw.prepare(`PRAGMA table_info(${table})`).all() as Array<{ name: string }>).map((column) => column.name)
      expect(columns('sessions')).not.toContain('extra_starts')

      const outcome = migrate(raw)

      expect(outcome.alreadyApplied).toEqual(earlier.map((migration) => migration.tag))
      expect(outcome.applied).toEqual(MIGRATIONS.slice(upTo + 1).map((migration) => migration.tag))
      expect(outcome.applied.length).toBeGreaterThan(0)
      expect(columns('notices')).toEqual(
        expect.arrayContaining(['kind', 'parent_session_id', 'child_session_id', 'text', 'limit_kind', 'allow_more', 'since'])
      )
      expect(columns('profiles')).toEqual(expect.arrayContaining(['remote_control', 'pi']))
      expect(columns('sessions')).toEqual(expect.arrayContaining(['remote_control_name', 'extra_starts']))
      expect(raw.prepare('SELECT name, command, exit_code, remote_control_name, extra_starts FROM sessions').all()).toEqual([
        { name: 'tests', command: 'pnpm test', exit_code: 2, remote_control_name: null, extra_starts: 0 }
      ])
      expect(raw.prepare('SELECT name, remote_control, pi FROM profiles').all()).toEqual([{ name: 'work', remote_control: null, pi: null }])
    } finally {
      raw.close()
    }
  })
})

describe('the walkthrough as the database opens', () => {
  /** Opens `file` as main does: migrated, then the walkthrough settled. */
  function openAsMain(file: string): Store {
    const opened = openStore({ file })
    settleWalkthrough(opened)
    return opened
  }

  it('starts the walkthrough at step 1 on a database this open created: a first start', async () => {
    await withFile((file, created) => {
      created.close()
      const fresh = openAsMain(join(dirname(file), 'fresh.db'))
      try {
        expect(readSettings(fresh).walkthrough).toEqual({ step: 1, workspace: null })
      } finally {
        fresh.close()
      }
    })
  })

  it('resumes the step it was closed on, and leaves a finished one finished', async () => {
    await withFile((file, created) => {
      created.close()
      const fresh = join(dirname(file), 'fresh.db')
      const first = openAsMain(fresh)
      writeSettings(first, { walkthrough: { step: 3, workspace: null } })
      first.close()

      const again = openAsMain(fresh)
      expect(readSettings(again).walkthrough).toEqual({ step: 3, workspace: null })
      writeSettings(again, { walkthrough: null })
      again.close()

      const done = openAsMain(fresh)
      try {
        expect(readSettings(done).walkthrough).toBeNull()
      } finally {
        done.close()
      }
    })
  })

  it('never starts it on a database that was already here: that start opens the shell', async () => {
    await withFile((file, created) => {
      // `withFile`'s own open created it; this one finds it there.
      created.close()
      const existing = openAsMain(file)
      try {
        expect(existing.migrations.applied).toEqual([])
        expect(readSettings(existing).walkthrough).toBeNull()
      } finally {
        existing.close()
      }
    })
  })
})

describe('settings', () => {
  it('returns defaults for an empty database', () => {
    expect(readSettings(store)).toEqual(DEFAULT_SETTINGS)
  })

  it('reads past a stored row for a setting this build does not have, and writes beside it', () => {
    store.raw.prepare('INSERT INTO app_settings (key, value) VALUES (?, ?)').run('upgradeNoteSeenAt', '"2026-11-13T09:00:00.000Z"')
    expect(readSettings(store)).toEqual(DEFAULT_SETTINGS)
    const firstRunCompletedAt = '2026-11-16T09:00:00.000Z'
    expect(writeSettings(store, { firstRunCompletedAt })).toEqual({ ...DEFAULT_SETTINGS, firstRunCompletedAt })
  })

  it('stands the panels apart unless the user chose a space, and keeps the one they chose', () => {
    expect(writeSettings(store, { theme: 'dark' }).paneGap).toBe(6)
    for (const paneGap of [0, 4]) {
      writeSettings(store, { paneGap })
      expect(readSettings(store).paneGap).toBe(paneGap)
    }
  })

  it('round-trips every value type in AppSettings', () => {
    const written = {
      theme: 'light',
      themeDark: 'graphite',
      themeLight: 'my-theme',
      paneGap: 4,
      cornerRadius: 0,
      density: 'compact',
      accentColor: '#4fc3b4',
      messageColor: 'grey',
      scanRoots: [dir, join(dir, 'other')],
      pinnedProjects: [join(dir, 'alpha'), join(dir, 'beta')],
      windowBounds: { width: 1280, height: 820, x: 40, y: 60 },
      // Every pane kind, because the validator checks each one's own fields and
      // a strip of only the field-less kinds would not exercise them.
      paneLayout: {
        root: {
          axis: 'row',
          children: [
            {
              panes: [
                { kind: 'project', path: dir },
                { kind: 'agent', name: 'lead' },
                { kind: 'content', files: dir },
                { kind: 'session', id: 7 }
              ],
              activeId: `project:${dir}`
            },
            {
              axis: 'column',
              children: [
                { panes: [{ kind: 'agent', name: 'lead' }], activeId: null },
                { panes: [{ kind: 'settings' }], activeId: null }
              ],
              sizes: [0.7, 0.3]
            }
          ],
          sizes: [0.6, 0.4]
        },
        focused: 1
      },
      firstRunCompletedAt: '2026-08-09T12:00:00.000Z',
      walkthrough: { step: 5, workspace: join(dir, 'my-work') },
      backendPaths: { 'claude-code': join(dir, 'claude.exe') },
      terminalFontFamily: 'Consolas',
      terminalFontSize: 17,
      terminalTextSmoothing: 'gray',
      terminalCursorStyle: 'bar',
      terminalCursorBlink: false,
      terminalScrollback: 2500,
      terminalShell: join(dir, 'pwsh.exe'),
      filesWrap: true,
      panelKey: 'Ctrl+KeyB',
      nextSessionKey: 'Alt+ArrowDown',
      previousSessionKey: 'Alt+ArrowUp',
      speechKey: 'F9',
      speechMicrophone: 'Desk microphone',
      railHidden: ['profiles', 'artifacts'],
      transcriptArchiveMaxBytes: 256 * 1024 * 1024,
      updateCheck: false,
      reachAnywhere: true,
      sharePages: true,
      speech: true,
      speechCleanup: true,
      speechWords: [{ word: 'Trackr', heard: ['tracker'], what: null }],
      localModelFolders: [join(dir, 'models')],
      localModelCard: 'none',
      localModelMemoryLimit: 8_589_934_592,
      localModelProgramFolder: join(dir, 'programs'),
      localModelProgram: join(dir, 'llama-server'),
      localModelServers: ['http://10.0.0.4:11434'],
      localModelPreset: join(dir, 'models.ini'),
      reachSshPort: 2222,
      reachRelay: 'https://relay.example',
      pushRelay: 'https://push.example',
      notifyDefault: 'needsMe',
      notifyFromComputer: true,
      browserReach: 'local',
      browserSearch: 'duckduckgo',
      browserMcp: false,
      browserMcpLocalOnly: true,
      restoreWithoutAsking: true,
      browserProjectUrls: { [join(dir, 'alpha').toLowerCase()]: 'http://localhost:5173/' },
      sessionMcp: false,
      desktopMcp: false,
      artifacts: false,
      sessionAgents: false,
      agentChildrenPerParent: 6,
      agentSessionsPerHost: 12,
      agentDepth: 3,
      agentStartsPerParent: 20,
      agentCommandsPerParent: 3,
      defaultBackend: 'codex',
      quitSessions: { local: 'keep' },
      hosts: [{ id: 'h1', name: 'build-box', transport: { kind: 'ssh', target: 'you@build-box' } }],
      profilesCopiedToHostAt: '2026-10-29T08:00:00.000Z',
      pluginsCopiedToHostAt: '2026-10-30T08:00:00.000Z',
      noticesSeen: { local: '2026-11-14T20:28:05.253Z', h1: '2026-11-14T23:15:23.444Z' },
      newSessionView: 'chat',
      sessionViews: { 'local/3': 'chat' },
      chatSideHidden: true
    } satisfies AppSettings

    writeSettings(store, written)

    expect(readSettings(store)).toEqual(written)
    // Every key of the interface, not merely the ones this test remembered to
    // list: a key added without a line here would otherwise round-trip untested.
    expect(Object.keys(written).sort()).toEqual(Object.keys(DEFAULT_SETTINGS).sort())
  })

  it('survives a restart', async () => {
    await withFile((file, onFile) => {
      writeSettings(onFile, { theme: 'dark', scanRoots: [dir] })
      onFile.close()

      const reopened = openStore({ file })
      try {
        expect(readSettings(reopened)).toMatchObject({ theme: 'dark', scanRoots: [dir] })
      } finally {
        reopened.close()
      }
    })
  })

  it('S2: ignores a stored run-sessions-in-the-local-host row an earlier version wrote, and takes the next write', () => {
    // An earlier version kept this switch; desktop.db keeps its row and the host
    // is the only path whatever it says.
    store.raw
      .prepare('INSERT INTO app_settings (key, value, updated_at) VALUES (?, ?, ?)')
      .run('sessionsInHost', JSON.stringify(false), '')

    const settings = readSettings(store)
    expect(settings).not.toHaveProperty('sessionsInHost')
    const fresh = openStore({ file: ':memory:' })
    try {
      expect(settings).toEqual(readSettings(fresh))
    } finally {
      fresh.close()
    }
    expect(() => writeSettings(store, { theme: 'dark' })).not.toThrow()
    expect(readSettings(store).theme).toBe('dark')
  })

  it('ignores a stored heavy-agents limit an earlier version wrote, and takes the next write', () => {
    // An earlier version kept a limit on heavy agents; Floti has none, and
    // desktop.db keeps the row, whatever it holds.
    for (const value of ['3', '0', '{oops']) {
      store.raw
        .prepare(
          'INSERT INTO app_settings (key, value, updated_at) VALUES (?, ?, ?) ' +
            'ON CONFLICT(key) DO UPDATE SET value = excluded.value'
        )
        .run('agentHeavyPerHost', value, '')

      const settings = readSettings(store)
      expect(settings).not.toHaveProperty('agentHeavyPerHost')
      const fresh = openStore({ file: ':memory:' })
      try {
        expect(settings).toEqual(readSettings(fresh))
      } finally {
        fresh.close()
      }
    }
    expect(() => writeSettings(store, readSettings(store))).not.toThrow()
    expect(() => writeSettings(store, { agentChildrenPerParent: 6 })).not.toThrow()
    expect(readSettings(store).agentChildrenPerParent).toBe(6)
  })

  it('has quitting end the sessions on this PC’s host until Settings keeps them, and keeps that choice across a restart', async () => {
    expect(quitEndsSessions(readSettings(store))).toBe(true)
    await withFile((file, onFile) => {
      writeSettings(onFile, { quitSessions: { [LOCAL_HOST_KEY]: 'keep' } })
      onFile.close()

      const reopened = openStore({ file })
      try {
        expect(readSettings(reopened).quitSessions).toEqual({ local: 'keep' })
        expect(quitEndsSessions(readSettings(reopened))).toBe(false)
        // A host on another computer with no entry of its own keeps them.
        expect(quitEndsSessions(readSettings(reopened), 'another host')).toBe(false)
      } finally {
        reopened.close()
      }
    })
  })

  it('S11: keeps each remote host’s quit choice on this device, Keep sessions running until set, while this PC’s still defaults to End', async () => {
    await withFile((file, onFile) => {
      const hosts = [
        { id: 'h-build', name: 'build-box', transport: { kind: 'ssh', target: 'build-box' } },
        { id: 'h-wsl', name: 'wsl', transport: { kind: 'command', program: 'wsl.exe', args: ['-d', 'Ubuntu', '--'] } }
      ] as const
      writeSettings(onFile, { hosts: [...hosts] })
      const fresh = readSettings(onFile)
      expect(quitEndsSessions(fresh)).toBe(true)
      expect(quitEndsSessions(fresh, 'h-build')).toBe(false)
      expect(quitEndsSessions(fresh, 'h-wsl')).toBe(false)

      // Changing one host's choice changes only that host's.
      writeSettings(onFile, { quitSessions: { ...fresh.quitSessions, 'h-build': 'end' } })
      onFile.close()

      const reopened = openStore({ file })
      try {
        const after = readSettings(reopened)
        expect(after.hosts).toEqual(hosts)
        expect(after.quitSessions).toEqual({ 'h-build': 'end' })
        expect(quitEndsSessions(after, 'h-build')).toBe(true)
        expect(quitEndsSessions(after, 'h-wsl')).toBe(false)
        expect(quitEndsSessions(after)).toBe(true)
      } finally {
        reopened.close()
      }
    })
  })

  it('ignores keys it does not recognise instead of surfacing them', () => {
    store.raw
      .prepare("INSERT INTO app_settings (key, value, updated_at) VALUES ('legacyKey', '1', '')")
      .run()
    // A key an earlier release kept, which no setting reads any more.
    store.raw
      .prepare(`INSERT INTO app_settings (key, value, updated_at) VALUES ('usageDisplay', '"cost"', '')`)
      .run()

    expect(readSettings(store)).toEqual(DEFAULT_SETTINGS)
    expect(readSettings(store)).not.toHaveProperty('usageDisplay')
  })

  it('S5: loads a host an earlier version saved with a role with the role dropped, and takes the next write', () => {
    const raw = store.raw.prepare('INSERT INTO app_settings (key, value, updated_at) VALUES (?, ?, ?)')
    const host = {
      id: 'h-build',
      name: 'build-box',
      transport: { kind: 'ssh', target: 'build-box' }
    }
    raw.run('hosts', JSON.stringify([{ ...host, role: 'operator' }]), '')

    const settings = readSettings(store)
    expect(settings.hosts).toEqual([host])
    expect(() => writeSettings(store, { hosts: [...settings.hosts] })).not.toThrow()
    expect(readSettings(store).hosts).toEqual([host])
  })

  it('reads what an older build wrote for pull requests, Config, History, Files and the browser, and takes the next write', () => {
    const raw = store.raw.prepare('INSERT INTO app_settings (key, value, updated_at) VALUES (?, ?, ?)')
    raw.run('railHidden', JSON.stringify(['pulls', 'config', 'history', 'files', 'browser', 'artifacts']), '')
    raw.run('prPollMinutes', JSON.stringify(15), '')
    raw.run('ghPath', JSON.stringify('C:\\tools\\gh.exe'), '')

    const settings = readSettings(store)
    // The rail no longer has a destination for any of them, and a list naming one
    // would be refused the next time anything on the rail was hidden.
    expect(settings.railHidden).toEqual(['artifacts'])
    expect(settings).not.toHaveProperty('prPollMinutes')
    expect(settings).not.toHaveProperty('ghPath')
    expect(() => writeSettings(store, { railHidden: [...settings.railHidden, 'agents'] })).not.toThrow()
    expect(readSettings(store).railHidden).toEqual(['artifacts', 'agents'])
  })

  describe('a pane layout written before panes were a tree', () => {
    const raw = (key: string, value: unknown): void => {
      store.raw
        .prepare('INSERT INTO app_settings (key, value, updated_at) VALUES (?, ?, ?)')
        .run(key, JSON.stringify(value), '')
    }
    const SETTINGS = { panes: [{ kind: 'settings' }], activeId: 'settings' }
    const LEAD = { panes: [{ kind: 'agent', name: 'lead' }], activeId: null }

    it('reads two groups as the row they were, with the divider where it was left', () => {
      raw('paneLayout', { groups: [SETTINGS, LEAD], focused: 1 })
      raw('paneSplitPct', 62)

      expect(readSettings(store).paneLayout).toEqual({
        root: { axis: 'row', children: [SETTINGS, LEAD], sizes: [0.38, 0.62] },
        focused: 1
      })
    })

    it('reads two groups at the old default split when the divider was never moved', () => {
      raw('paneLayout', { groups: [SETTINGS, LEAD], focused: 0 })

      expect(readSettings(store).paneLayout).toEqual({
        root: { axis: 'row', children: [SETTINGS, LEAD], sizes: [0.55, 0.45] },
        focused: 0
      })
    })

    it('reads one group as that group, and the result is a layout the writer accepts', () => {
      raw('paneLayout', { groups: [SETTINGS], focused: 0 })

      const { paneLayout } = readSettings(store)
      expect(paneLayout).toEqual({ root: SETTINGS, focused: 0 })
      expect(validateSetting('paneLayout', paneLayout)).toBeNull()
    })

    it('reads a layout saved before there were other hosts as this PC’s, and keeps another host’s tabs with their host', () => {
      const before = { root: { panes: [{ kind: 'session', id: 5 }, { kind: 'project', path: 'C:\\a' }], activeId: null }, focused: 0 }
      raw('paneLayout', before)
      expect(readSettings(store).paneLayout).toEqual(before)

      const mixed = {
        root: {
          panes: [
            { kind: 'session', id: 5 },
            { kind: 'session', id: 5, host: 'h-build' },
            { kind: 'terminal', id: 1, path: 'C:\\a', pterm: 3, startedAtMs: 1_766_000_000_000 },
            { kind: 'terminal', id: 2, path: '/a', pterm: 3, startedAtMs: 1_766_000_000_001, host: 'h-build' },
            { kind: 'project', path: '/srv/app', host: 'h-build' },
            { kind: 'file', root: '/srv/app', path: '/srv/app/README.md', host: 'h-build' },
            { kind: 'plugin', plugin: 'sample', tab: 'detail', params: {}, title: null, host: 'h-build' }
          ],
          activeId: 'host:h-build/session:5'
        },
        focused: 0
      }
      expect(validateSetting('paneLayout', mixed)).toBeNull()
      writeSettings(store, { paneLayout: mixed as never })
      expect(readSettings(store).paneLayout).toEqual(mixed)
    })

    it('refuses a tab naming this PC’s key, an empty host, or a host on a tab that has none', () => {
      const one = (pane: Record<string, unknown>) => ({ root: { panes: [pane], activeId: null }, focused: 0 })
      expect(validateSetting('paneLayout', one({ kind: 'session', id: 5, host: 'local' }))).toMatch(/this PC/)
      expect(validateSetting('paneLayout', one({ kind: 'session', id: 5, host: '' }))).toMatch(/host/)
      expect(validateSetting('paneLayout', one({ kind: 'settings', host: 'h-build' }))).toMatch(/no host/)
    })

    it('reads a value that is neither shape as no layout, and no key for the old divider', () => {
      raw('paneLayout', { panes: [] })
      raw('paneSplitPct', 62)

      const settings = readSettings(store)
      expect(settings.paneLayout).toBeNull()
      expect(settings).not.toHaveProperty('paneSplitPct')
    })
  })

  it('falls back to the default for a value that is not valid JSON', () => {
    store.raw
      .prepare("INSERT INTO app_settings (key, value, updated_at) VALUES ('theme', '{oops', '')")
      .run()

    expect(readSettings(store).theme).toBe(DEFAULT_SETTINGS.theme)
  })
})

/** Two groups to split, for the validator's split cases. */
const H = { panes: [{ kind: 'agent', name: 'lead' }], activeId: null }
const S = { panes: [{ kind: 'settings' }], activeId: null }

/** Splits nested `depth` deep, alternating axis, each beside one group. */
function nested(depth: number): unknown {
  let node: unknown = H
  for (let level = 0; level < depth; level += 1) {
    node = { axis: level % 2 === 0 ? 'row' : 'column', children: [node, S], sizes: [0.5, 0.5] }
  }
  return node
}

describe('the carry of host settings to the local host', () => {
  const row = (key: string, value: string): void => {
    store.raw.prepare('INSERT INTO app_settings (key, value) VALUES (?, ?)').run(key, value)
  }
  const keys = (): string[] =>
    (store.raw.prepare('SELECT key FROM app_settings ORDER BY key').all() as Array<{ key: string }>).map((each) => each.key)

  it('reads this device’s rows for the settings a host keeps, each validated, and nothing else', () => {
    writeSettings(store, { sessionAgents: false, agentDepth: 3, theme: 'dark', browserMcpLocalOnly: true })
    row('terminalShell', 'null')
    row('agentChildrenPerParent', '99')
    row('claudePath', '{not json')
    expect(hostSettingsToCarry(store)).toEqual({ sessionAgents: false, agentDepth: 3, terminalShell: null })
  })

  it('keeps none of them once carried, never carries again, and reads the defaults after', () => {
    writeSettings(store, { sessionAgents: false, desktopMcp: false, theme: 'dark' })
    finishHostSettingsCarry(store, '2026-11-17T10:00:00.000Z')
    expect(hostSettingsToCarry(store)).toBeNull()
    expect(keys()).toEqual(['hostSettingsCarriedAt', 'theme'])
    // The marker is no setting.
    expect(readSettings(store)).toEqual({ ...DEFAULT_SETTINGS, theme: 'dark' })
  })

  it('carries again only when a dev run or a test asks, with the rows it wrote', () => {
    finishHostSettingsCarry(store)
    writeSettings(store, { backendPaths: { 'claude-code': join(dir, 'claude.exe') } })
    expect(hostSettingsToCarry(store)).toBeNull()
    carryHostSettingsAgain(store)
    expect(hostSettingsToCarry(store)).toEqual({ backendPaths: { 'claude-code': join(dir, 'claude.exe') } })
  })

  it('carries a claudePath stored before every agent had one as Claude Code’s program, and drops it once carried', () => {
    row('claudePath', JSON.stringify(join(dir, 'claude.exe')))
    expect(hostSettingsToCarry(store)).toEqual({ backendPaths: { 'claude-code': join(dir, 'claude.exe') } })
    // Beside another agent's program, it is added to them.
    writeSettings(store, { backendPaths: { pi: join(dir, 'pi.exe') } })
    expect(hostSettingsToCarry(store)).toEqual({
      backendPaths: { pi: join(dir, 'pi.exe'), 'claude-code': join(dir, 'claude.exe') }
    })
    // A Claude Code program chosen since wins over it.
    writeSettings(store, { backendPaths: { 'claude-code': join(dir, 'newer.exe') } })
    expect(hostSettingsToCarry(store)).toEqual({ backendPaths: { 'claude-code': join(dir, 'newer.exe') } })
    // One that is not an absolute path is not carried.
    writeSettings(store, { backendPaths: {} })
    store.raw.prepare('DELETE FROM app_settings WHERE key = ?').run('claudePath')
    row('claudePath', JSON.stringify('claude'))
    expect(hostSettingsToCarry(store)).toEqual({ backendPaths: {} })
    finishHostSettingsCarry(store)
    expect(keys()).not.toContain('claudePath')
  })
})

describe('settings validation', () => {
  /**
   * Every key, with a value that fits and one that does not.
   *
   * The good column is not decoration: a rejection test whose valid case is
   * never exercised cannot tell "the validator is right" from "the validator
   * refuses everything", which is the same trap CLAUDE.md's fixture rule
   * describes. Both columns run against the same key.
   */
  const cases: Array<{
    key: keyof typeof DEFAULT_SETTINGS
    good: unknown[]
    bad: unknown[]
  }> = [
    {
      key: 'theme',
      good: ['system', 'light', 'dark'],
      bad: ['purple', 'Dark', '', null, 1, ['dark'], { theme: 'dark' }]
    },
    {
      key: 'themeDark',
      good: ['nocturne', 'graphite', 'my-theme', 'a', 'x'.repeat(48)],
      bad: ['Nocturne', 'my theme', '-lead', 'trail-', 'two--dashes', '', 'x'.repeat(49), null, 1]
    },
    {
      key: 'themeLight',
      good: ['daylight', 'solarized-light-2'],
      bad: ['../daylight', 'day_light', null]
    },
    {
      key: 'paneGap',
      good: [0, 6, 12],
      bad: [-1, 13, 6.5, '6', null]
    },
    {
      key: 'cornerRadius',
      good: [0, 3, 8],
      bad: [-1, 9, 3.5, '3px', null]
    },
    {
      key: 'density',
      good: ['comfortable', 'compact'],
      bad: ['Compact', 'cozy', null, 0]
    },
    {
      key: 'accentColor',
      good: [null, '#6ca6f5', '#000000'],
      bad: ['#6CA6F5', '#6ca6f', '#6ca6f5ff', 'rgb(1 2 3)', 'blue', '', 6, {}]
    },
    {
      key: 'messageColor',
      good: [null, 'grey', '#6ca6f5'],
      bad: ['#6CA6F5', 'gray', 'blue', '', 6, {}]
    },
    {
      key: 'scanRoots',
      good: [[], [join(tmpdir(), 'a')], [join(tmpdir(), 'a'), join(tmpdir(), 'b')]],
      bad: [null, 'C:\\work', ['repos/floti'], ['../up'], [''], [17], [null]]
    },
    {
      key: 'pinnedProjects',
      // Absolute paths, as a set. Two spellings of one path is the interesting
      // rejection: the comparison is case-insensitive, so `C:\Repos\Api` and `c:\repos\api` would present
      // as two rows in a section where un-pinning either removes both. Mixed
      // case across *different* paths is fine and is in the good column.
      good: [
        [],
        [join(tmpdir(), 'alpha')],
        [join(tmpdir(), 'alpha'), join(tmpdir(), 'Beta')],
        [join(tmpdir(), 'a folder with spaces')]
      ],
      bad: [
        [join(tmpdir(), 'alpha'), join(tmpdir(), 'ALPHA')],
        [join(tmpdir(), 'alpha'), join(tmpdir(), 'alpha')],
        ['repos/floti'],
        ['../up'],
        [''],
        ['   '],
        [17],
        [null],
        join(tmpdir(), 'alpha'),
        null,
        {},
        Array.from({ length: PINNED_PROJECTS_MAX + 1 }, (_, i) => join(tmpdir(), `p${String(i)}`))
      ]
    },
    {
      key: 'backendPaths',
      good: [
        {},
        { 'claude-code': join(tmpdir(), 'claude.exe') },
        { 'claude-code': join(tmpdir(), 'claude.exe'), pi: join(tmpdir(), 'pi') }
      ],
      bad: [
        'claude',
        null,
        [],
        42,
        { 'claude-code': 'claude' },
        { 'claude-code': 'bin\\claude.exe' },
        { 'claude-code': '' },
        { '': join(tmpdir(), 'x') }
      ]
    },
    {
      key: 'windowBounds',
      good: [null, { width: 1280, height: 820 }, { width: 1280, height: 820, x: 40, y: 60 }],
      bad: [
        { width: 0, height: 820 },
        { width: -1280, height: 820 },
        { width: 1280 },
        { width: '1280', height: '820' },
        { width: 1280, height: 820, x: 'left', y: 60 },
        { width: Number.NaN, height: 820 },
        [1280, 820],
        'maximized'
      ]
    },
    {
      key: 'paneLayout',
      good: [
        null,
        { root: { panes: [], activeId: null }, focused: 0 },
        { root: { panes: [{ kind: 'settings' }], activeId: 'settings' }, focused: 0 },
        {
          root: {
            axis: 'row',
            children: [
              {
                panes: [
                  { kind: 'project', path: 'C:\\work\\floti' },
                  { kind: 'pr', repoPath: 'C:\\work\\floti', number: 7 },
                  { kind: 'pulls' },
                  { kind: 'session', id: 12 }
                ],
                activeId: 'session:12'
              },
              {
                axis: 'column',
                children: [
                  // Retired kinds, which load and open nothing.
                  { panes: [{ kind: 'config' }, { kind: 'content' }, { kind: 'history' }], activeId: null },
                  {
                    panes: [
                      { kind: 'settings' },
                      { kind: 'file', root: 'C:\\work\\floti', path: 'C:\\work\\floti\\README.md' }
                    ],
                    activeId: null
                  }
                ],
                sizes: [0.5, 0.5]
              },
              { panes: [{ kind: 'settings' }], activeId: null }
            ],
            sizes: [0.4, 0.35, 0.25]
          },
          focused: 2
        },
        // A plugin's tab: bare, and with parameters and a title of its own.
        {
          root: {
            panes: [
              { kind: 'plugin', plugin: 'sample', tab: 'detail', params: {}, title: null },
              { kind: 'plugin', plugin: 'sample', tab: 'run', params: { run: 1234, live: true, name: 'a b' }, title: 'Run 1234' }
            ],
            activeId: null
          },
          focused: 0
        },
        // An agent's page, on this PC and on another host.
        {
          root: { panes: [{ kind: 'agent', name: 'lead' }, { kind: 'agent', name: 'worker-2', host: 'buildbox' }], activeId: null },
          focused: 0
        },
        // A plugin's one tab holding its pages, with the page in front named.
        {
          root: {
            panes: [
              {
                kind: 'plugin-pages',
                plugin: 'trackr',
                pages: [
                  { tab: 'view', params: {}, title: null },
                  { tab: 'view', params: { id: 'FLOTI-13' }, title: 'FLOTI-13' }
                ],
                active: 'plugin-page:trackr/view?{"id":"FLOTI-13"}'
              }
            ],
            activeId: 'plugin-pages:trackr'
          },
          focused: 0
        }
      ],
      bad: [
        // An agent's page whose name is not an agent's name.
        { root: { panes: [{ kind: 'agent', name: 'Not A Name' }], activeId: null }, focused: 0 },
        // A plugin's pages tab with no pages, a page that is not one a
        // manifest could open, or a front page that is not a page id.
        { root: { panes: [{ kind: 'plugin-pages', plugin: 'trackr', pages: [], active: null }], activeId: null }, focused: 0 },
        {
          root: {
            panes: [{ kind: 'plugin-pages', plugin: 'trackr', pages: [{ tab: 'View', params: {}, title: null }], active: null }],
            activeId: null
          },
          focused: 0
        },
        {
          root: {
            panes: [{ kind: 'plugin-pages', plugin: 'trackr', pages: [{ tab: 'view', params: {}, title: null }], active: 3 }],
            activeId: null
          },
          focused: 0
        },
        // A plugin's tab with an id no manifest could have, a tab name with
        // capitals, parameters that are not a flat record, or an empty title.
        { root: { panes: [{ kind: 'plugin', plugin: 'Sample', tab: 'detail', params: {}, title: null }], activeId: null }, focused: 0 },
        { root: { panes: [{ kind: 'plugin', plugin: 'sample', tab: 'Detail', params: {}, title: null }], activeId: null }, focused: 0 },
        { root: { panes: [{ kind: 'plugin', plugin: 'sample', tab: 'run', params: { run: { id: 1 } }, title: null }], activeId: null }, focused: 0 },
        { root: { panes: [{ kind: 'plugin', plugin: 'sample', tab: 'run', params: [], title: null }], activeId: null }, focused: 0 },
        { root: { panes: [{ kind: 'plugin', plugin: 'sample', tab: 'run', title: null }], activeId: null }, focused: 0 },
        { root: { panes: [{ kind: 'plugin', plugin: 'sample', tab: 'run', params: {}, title: '' }], activeId: null }, focused: 0 },
        // Not a layout at all.
        [],
        'history',
        42,
        { focused: 0 },
        { root: null, focused: 0 },
        { root: [], focused: 0 },
        // The shape a layout had before panes were a tree. Read back, it is
        // upgraded (`upgradeSavedLayout`); written, it is a bug in the writer.
        { groups: [{ panes: [{ kind: 'settings' }], activeId: 'settings' }], focused: 0 },
        // The single strip that shape replaced.
        { panes: [{ kind: 'settings' }], activeId: 'settings' },
        // A split of fewer than two, across no axis, or with a share missing,
        // spare, zero, negative or not a number.
        { root: { axis: 'row', children: [{ panes: [{ kind: 'settings' }], activeId: null }], sizes: [1] }, focused: 0 },
        {
          root: { axis: 'diagonal', children: [H, S], sizes: [0.5, 0.5] },
          focused: 0
        },
        { root: { axis: 'row', children: [H, S], sizes: [1] }, focused: 0 },
        { root: { axis: 'row', children: [H, S], sizes: [0.5, 0.25, 0.25] }, focused: 0 },
        { root: { axis: 'row', children: [H, S], sizes: [1, 0] }, focused: 0 },
        { root: { axis: 'row', children: [H, S], sizes: [1.5, -0.5] }, focused: 0 },
        { root: { axis: 'row', children: [H, S], sizes: [0.5, Number.NaN] }, focused: 0 },
        { root: { axis: 'row', children: [H, S], sizes: ['0.5', '0.5'] }, focused: 0 },
        { root: { axis: 'row', children: [H, S] }, focused: 0 },
        { root: { axis: 'row', children: [H, null], sizes: [0.5, 0.5] }, focused: 0 },
        // An empty group beside a full one: `toSaved` never writes one, so one
        // here is a writer that has stopped normalising.
        { root: { axis: 'row', children: [H, { panes: [], activeId: null }], sizes: [0.5, 0.5] }, focused: 0 },
        // Nested past any arrangement a person could make.
        { root: nested(40), focused: 0 },
        // A focus that names no group.
        { root: { panes: [], activeId: null }, focused: 1 },
        { root: { axis: 'row', children: [H, S], sizes: [0.5, 0.5] }, focused: 2 },
        { root: { panes: [], activeId: null }, focused: -1 },
        { root: { panes: [], activeId: null }, focused: 0.5 },
        { root: { panes: [], activeId: null } },
        { root: { activeId: null }, focused: 0 },
        // A kind this build does not have, which is the shape a renamed pane
        // would arrive in.
        { root: { panes: [{ kind: 'renamed' }], activeId: null }, focused: 0 },
        // A terminal is written down with its folder, its host's id for it and when it started.
        { root: { panes: [{ kind: 'terminal', id: 1, path: 'C:\\a', startedAtMs: 5 }], activeId: null }, focused: 0 },
        { root: { panes: [{ kind: 'terminal', id: 1, path: 'C:\\a', pterm: 2 }], activeId: null }, focused: 0 },
        { root: { panes: [{ kind: 'terminal', id: 1, pterm: 2, startedAtMs: 5 }], activeId: null }, focused: 0 },
        // A session is written down by its row id, and only by one; browser
        // tabs and the restore offer never are. See `SavedPane`.
        { root: { panes: [{ kind: 'session' }], activeId: null }, focused: 0 },
        { root: { panes: [{ kind: 'session', id: '1' }], activeId: null }, focused: 0 },
        { root: { panes: [{ kind: 'session', id: 0 }], activeId: null }, focused: 0 },
        { root: { panes: [{ kind: 'session', id: 1.5 }], activeId: null }, focused: 0 },
        { root: { panes: [{ kind: 'browser', id: 1 }], activeId: null }, focused: 0 },
        { root: { panes: [{ kind: 'browser' }], activeId: null }, focused: 0 },
        { root: { panes: [{ kind: 'restore' }], activeId: null }, focused: 0 },
        { root: { panes: [{ kind: 'project' }], activeId: null }, focused: 0 },
        // A file is read inside its project, so it is written down with both.
        { root: { panes: [{ kind: 'file', path: 'C:\\a\\b.ts' }], activeId: null }, focused: 0 },
        { root: { panes: [{ kind: 'file', root: 'C:\\a' }], activeId: null }, focused: 0 },
        { root: { panes: [{ kind: 'file', root: '', path: 'C:\\a\\b.ts' }], activeId: null }, focused: 0 },
        { root: { panes: [{ kind: 'project', path: '' }], activeId: null }, focused: 0 },
        { root: { panes: ['settings'], activeId: null }, focused: 0 },
        // An id is compared against tabs, never parsed, so anything that is not
        // a string cannot match one.
        { root: { panes: [], activeId: 7 }, focused: 0 },
        // Longer than any workspace, counted across every group: a runaway list
        // is a bug, not an arrangement.
        {
          root: {
            axis: 'row',
            children: [
              { panes: Array.from({ length: 60 }, () => ({ kind: 'settings' })), activeId: null },
              { panes: Array.from({ length: 41 }, () => ({ kind: 'settings' })), activeId: null }
            ],
            sizes: [0.5, 0.5]
          },
          focused: 0
        }
      ]
    },
    {
      key: 'firstRunCompletedAt',
      good: [null, '2026-08-11T09:00:00.000Z'],
      bad: ['soon', '', 1786353684315, {}]
    },
    {
      key: 'walkthrough',
      good: [null, { step: 1, workspace: null }, { step: 5, workspace: 'C:\\Users\\you\\Projects\\my-work' }],
      bad: [
        {},
        { step: 0, workspace: null },
        { step: 6, workspace: null },
        { step: 7, workspace: null },
        { step: '2', workspace: null },
        { step: 3 },
        { step: 5, workspace: '' },
        { step: 5, workspace: 42 },
        { step: 2, workspace: null, done: true },
        [],
        'welcome'
      ]
    },
    {
      key: 'noticesSeen',
      good: [{}, { local: '2026-11-14T20:28:05.253Z' }, { local: '2026-11-14T20:28:05Z', 'h-build': '2026-11-14T23:15:23.444Z' }],
      bad: [
        null,
        [],
        '2026-11-14T20:28:05.253Z',
        { local: null },
        { local: 'soon' },
        { '': '2026-11-14T20:28:05.253Z' },
        Object.fromEntries(Array.from({ length: 65 }, (_, i) => [`h${String(i)}`, '2026-11-14T20:28:05.253Z']))
      ]
    },
    {
      key: 'terminalFontFamily',
      good: [null, 'Consolas', 'Cascadia Mono', 'MesloLGS NF'],
      bad: [
        '',
        '   ',
        // A stack, which would read as though it replaced the default one.
        'Fira Code, monospace',
        // Everything below ends a `font-family` declaration and starts
        // something else, inside an inline style xterm writes for us.
        'x; color: red',
        'x">',
        'x/*',
        42,
        ['Consolas']
      ]
    },
    {
      key: 'terminalFontSize',
      good: [8, 14, 32],
      bad: [7, 33, 0, -14, 14.5, '14', null, Number.NaN, Number.POSITIVE_INFINITY]
    },
    {
      key: 'terminalTextSmoothing',
      good: ['color', 'gray'],
      bad: ['grey', 'GRAY', '', null, true]
    },
    {
      key: 'terminalCursorStyle',
      good: ['block', 'underline', 'bar'],
      bad: ['beam', 'BLOCK', '', null, 0]
    },
    {
      key: 'terminalCursorBlink',
      good: [true, false],
      bad: ['true', 1, 0, null, {}]
    },
    {
      key: 'terminalScrollback',
      good: [500, 10_000, 200_000],
      bad: [499, 200_001, 0, -1, 1000.5, '10000', null]
    },
    {
      key: 'terminalShell',
      good: [null, join(tmpdir(), 'pwsh.exe'), join(tmpdir(), 'bin', 'bash')],
      bad: ['pwsh.exe', 'bin\\pwsh.exe', '', 42, {}]
    },
    {
      // Whether a file wraps. `'true'` and `1` are in the bad column because
      // this value is read straight into a class decision, where any truthy
      // string would switch wrapping on and `'false'` would too.
      key: 'filesWrap',
      good: [true, false],
      bad: ['true', 'false', 1, 0, null, {}, []]
    },
    {
      key: 'panelKey',
      good: [null, 'Ctrl+Space', 'F9'],
      bad: ['', 'Space', 'space+ctrl', 1]
    },
    {
      key: 'nextSessionKey',
      good: [null, 'Ctrl+Shift+ArrowDown', 'F9'],
      bad: ['', 'ArrowDown', 'Ctrl+KeyC', 1]
    },
    {
      key: 'previousSessionKey',
      good: [null, 'Ctrl+Shift+ArrowDown', 'F9'],
      bad: ['', 'ArrowDown', 'Ctrl+KeyC', 1]
    },
    {
      key: 'speechKey',
      good: [null, 'ControlRight', 'F9'],
      bad: ['', 'ControlLeft', 'Ctrl+KeyC', 1]
    },
    {
      key: 'speechMicrophone',
      good: [null, 'Desk microphone'],
      bad: ['', ' ', 1]
    },
    {
      // `settings` is the one destination that may never be hidden, so it is
      // refused here rather than trusted to the rail's menu.
      key: 'railHidden',
      good: [
        [],
        ['agents'],
        ['sessions', 'profiles', 'agents', 'artifacts'],
        // A plugin's rail icon, by its prefixed id.
        ['plugin:sample', 'agents']
      ],
      bad: [
        null,
        'agents',
        ['settings'],
        ['content'],
        // Retired with the pull request surface, Config's page and History's; `readSettings` drops them.
        ['pulls'],
        ['config'],
        ['history'],
        ['agents', 'agents'],
        [1],
        [''],
        {},
        ['plugin:'],
        ['plugin:Sample'],
        ['plugin:sample', 'plugin:sample']
      ]
    },
    {
      // A byte count, and null is in the *bad* column deliberately: there is no
      // "no ceiling" for this key. The archive is always on and always bounded,
      // and an unbounded one is the state `desktop.db` is not allowed to reach.
      key: 'transcriptArchiveMaxBytes',
      good: [1024, 1024 ** 3, 64 * 1024 ** 3],
      bad: [1023, 0, -1, 64 * 1024 ** 3 + 1, 1024.5, '1073741824', null, {}]
    },
    {
      key: 'reachAnywhere',
      good: [true, false],
      bad: ['true', 1, null, {}]
    },
    {
      key: 'sharePages',
      good: [true, false],
      bad: ['true', 1, null, {}]
    },
    {
      key: 'speech',
      good: [true, false],
      bad: ['true', 1, null, {}]
    },
    {
      key: 'speechCleanup',
      good: [true, false],
      bad: ['true', 1, null, {}]
    },
    {
      key: 'speechWords',
      good: [[], [{ word: 'Trackr', heard: ['tracker'], what: null }]],
      bad: [null, 'Trackr', ['Trackr'], [{ word: '', heard: [], what: null }], [{ word: 'Trackr', heard: 'tracker', what: null }]]
    },
    {
      key: 'localModelFolders',
      good: [[], [join(tmpdir(), 'models')]],
      bad: [null, 'models', ['models'], [''], [tmpdir(), tmpdir()], [4]]
    },
    {
      key: 'localModelCard',
      good: ['automatic', 'none', 'a-card-2'],
      bad: ['', 'A Card', null, 4]
    },
    {
      key: 'localModelMemoryLimit',
      good: [null, 2 ** 30, 2 ** 50],
      bad: [0, 2 ** 30 - 1, 2 ** 51, 2.5, '8']
    },
    {
      key: 'localModelProgramFolder',
      good: [null, tmpdir()],
      bad: ['', 'llama', 4]
    },
    {
      key: 'localModelProgram',
      good: [null, join(tmpdir(), 'llama-server')],
      bad: ['', 'llama-server', 4]
    },
    {
      key: 'localModelPreset',
      good: [null, join(tmpdir(), 'models.ini')],
      bad: ['', 'models.ini', 4]
    },
    {
      key: 'localModelServers',
      good: [[], ['http://localhost:11434', 'https://models.example/v1']],
      bad: [null, 'http://localhost:11434', ['localhost:11434'], ['http://a', 'http://a/'], [4]]
    },
    {
      key: 'reachSshPort',
      good: [1, 22, 65_535],
      bad: [0, 65_536, 22.5, '22', null, {}]
    },
    {
      key: 'reachRelay',
      good: ['', 'https://relay.example', 'http://10.0.0.4:3340'],
      bad: ['relay.example', 'ftp://relay.example', 'https://me:pw@relay.example', ' ', null, 4]
    },
    {
      key: 'pushRelay',
      good: ['https://push.example', 'https://push.example/floti'],
      bad: ['', 'push.example', 'http://push.example', 'https://me:pw@push.example', null, 4]
    },
    {
      key: 'newSessionView',
      good: ['terminal', 'chat'],
      bad: ['', 'Chat', true, null]
    },
    {
      key: 'sessionViews',
      good: [{}, { 'local/3': 'chat', 'h1/12': 'terminal' }],
      bad: [null, [], { 'local/3': 'web' }, { local: 'chat' }, Object.fromEntries(Array.from({ length: 201 }, (_, id) => [`local/${String(id)}`, 'chat']))]
    },
    {
      key: 'chatSideHidden',
      good: [true, false],
      bad: ['true', 1, null]
    },
    {
      key: 'notifyDefault',
      good: ['every', 'needsMe', 'off'],
      bad: ['', 'Every', 'none', true, null, 4]
    },
    {
      key: 'notifyFromComputer',
      good: [true, false],
      bad: ['true', 1, null]
    },
    {
      key: 'updateCheck',
      good: [true, false],
      bad: ['true', 'false', 1, 0, null, {}, []]
    },
    {
      key: 'browserReach',
      good: ['web', 'local'],
      bad: ['none', 'Web', 'loopback', '', null, true, ['web']]
    },
    {
      key: 'browserSearch',
      good: ['google', 'duckduckgo', 'bing', 'off'],
      bad: ['Google', 'yahoo', '', null, false, ['google']]
    },
    {
      // `'false'` is the interesting rejection for both, and it is the same one
      // `updateCheck` has: a row hand-edited into that string would switch the
      // endpoint **on** while the pane read it as off, since every non-empty
      // string is truthy.
      key: 'browserMcp',
      good: [true, false],
      bad: ['false', 'true', 0, 1, null, [], {}]
    },
    {
      key: 'browserMcpLocalOnly',
      good: [true, false],
      bad: ['false', 'true', 0, 1, null, [], {}]
    },
    {
      // And the same again for the session tools, which decide the same thing:
      // whether a route exists at all.
      key: 'sessionMcp',
      good: [true, false],
      bad: ['false', 'true', 0, 1, null, [], {}]
    },
    {
      // The desktop tools: whether the host serves the family at all.
      key: 'desktopMcp',
      good: [true, false],
      bad: ['false', 'true', 0, 1, null, [], {}]
    },
    {
      key: 'artifacts',
      good: [true, false],
      bad: ['false', 'true', 0, 1, null, [], {}]
    },
    {
      // `'false'` would switch the family on while the pane read it as off.
      key: 'sessionAgents',
      good: [true, false],
      bad: ['false', 'true', 0, 1, null, [], {}]
    },
    {
      // Whole numbers inside the range the host accepts: the host refuses a
      // limit outside it, and its refusal would take the write's other settings
      // with it.
      key: 'agentChildrenPerParent',
      good: [1, 4, 32],
      bad: [0, -1, 33, 2.5, '4', null, NaN, Infinity, true, {}]
    },
    {
      key: 'agentSessionsPerHost',
      good: [1, 8, 128],
      bad: [0, -1, 129, 2.5, '8', null, NaN, Infinity, true, {}]
    },
    {
      key: 'agentDepth',
      good: [1, 2, 8],
      bad: [0, -1, 9, 1.5, '2', null, NaN, Infinity, true, {}]
    },
    {
      key: 'agentStartsPerParent',
      good: [1, 16, 1000],
      bad: [0, -1, 1001, 16.5, '16', null, NaN, Infinity, true, {}]
    },
    {
      // Counted apart from the agent limits, with the same range the host takes.
      key: 'agentCommandsPerParent',
      good: [1, 4, 32],
      bad: [0, -1, 33, 4.5, '4', null, NaN, Infinity, true, {}]
    },
    {
      // An id the launchers look up among the host's backends; the plain
      // backend runs a command line and is no agent CLI to start on.
      key: 'defaultBackend',
      good: ['claude-code', 'codex', 'my_agent.2'],
      bad: ['', ' codex', 'two words', '-codex', 'shell', 'x'.repeat(65), null, 4, true, {}]
    },
    {
      // A string that reads as off would reopen sessions unasked.
      key: 'restoreWithoutAsking',
      good: [true, false],
      bad: ['false', 'true', 0, 1, null, [], {}]
    },
    {
      // A choice that is neither would read as "end" and end sessions the user
      // meant to keep.
      key: 'quitSessions',
      good: [{}, { local: 'end' }, { local: 'keep' }, { local: 'end', 'SHA256:abc': 'keep' }],
      bad: [null, [], 'keep', { local: 'stop' }, { local: true }, { local: null }, { '': 'end' }, { ' ': 'keep' }]
    },
    {
      // A target that starts with a dash would reach ssh as an option, and a
      // host keyed `local` would take this PC's quit choice.
      key: 'hosts',
      good: [
        [],
        [{ id: 'a', name: 'build-box', transport: { kind: 'ssh', target: 'you@build-box' } }],
        [
          { id: 'a', name: 'build-box', transport: { kind: 'ssh', target: 'build-box' } },
          { id: 'b', name: 'wsl', transport: { kind: 'command', program: 'wsl.exe', args: ['-d', 'Ubuntu Dev'] } },
          { id: 'c', name: 'tunnel', transport: { kind: 'command', program: 'C:\\tools\\tunnel.exe', args: [] } }
        ]
      ],
      bad: [
        null,
        {},
        'build-box',
        [{ id: 'local', name: 'x', transport: { kind: 'ssh', target: 'x' } }],
        [{ id: '', name: 'x', transport: { kind: 'ssh', target: 'x' } }],
        [{ id: 'a', name: '', transport: { kind: 'ssh', target: 'x' } }],
        [{ id: 'a', name: ' x ', transport: { kind: 'ssh', target: 'x' } }],
        [{ id: 'a', name: 'This PC', transport: { kind: 'ssh', target: 'x' } }],
        [{ id: 'a', name: 'x', transport: { kind: 'ssh', target: '' } }],
        [{ id: 'a', name: 'x', transport: { kind: 'ssh', target: '-oProxyCommand=evil' } }],
        [{ id: 'a', name: 'x', transport: { kind: 'ssh', target: 'build box' } }],
        [{ id: 'a', name: 'x', transport: { kind: 'telnet', target: 'x' } }],
        [{ id: 'a', name: 'x', transport: { kind: 'command', program: '', args: [] } }],
        [{ id: 'a', name: 'x', transport: { kind: 'command', program: 'wsl.exe', args: [1] } }],
        [{ id: 'a', name: 'x', transport: { kind: 'command', program: 'wsl.exe' } }],
        [
          { id: 'a', name: 'x', transport: { kind: 'ssh', target: 'x' } },
          { id: 'a', name: 'y', transport: { kind: 'ssh', target: 'y' } }
        ],
        [
          { id: 'a', name: 'box', transport: { kind: 'ssh', target: 'x' } },
          { id: 'b', name: 'Box', transport: { kind: 'ssh', target: 'y' } }
        ],
        Array.from({ length: 33 }, (_, i) => ({ id: `h${String(i)}`, name: `h${String(i)}`, transport: { kind: 'ssh', target: 'x' } }))
      ]
    },
    {
      // A value that is not an instant would read as "copied" and never copy.
      key: 'profilesCopiedToHostAt',
      good: [null, '2026-10-29T08:00:00.000Z'],
      bad: ['yes', '', 0, true, {}]
    },
    {
      // A value that is not an instant would read as "copied" and never copy.
      key: 'pluginsCopiedToHostAt',
      good: [null, '2026-10-30T08:00:00.000Z'],
      bad: ['yes', '', 0, true, {}]
    },
    {
      key: 'browserProjectUrls',
      good: [
        {},
        { [join(tmpdir(), 'alpha').toLowerCase()]: 'http://localhost:5173/' },
        {
          [join(tmpdir(), 'alpha').toLowerCase()]: 'http://localhost:5173/',
          [join(tmpdir(), 'beta').toLowerCase()]: 'https://example.com/'
        }
      ],
      bad: [
        null,
        [],
        'http://localhost:5173/',
        // Not lower-cased, so two spellings of one project would each keep a
        // URL and the second would never be found.
        { [join(tmpdir(), 'Alpha')]: 'http://localhost:5173/' },
        { 'repos/alpha': 'http://localhost:5173/' },
        { [join(tmpdir(), 'alpha').toLowerCase()]: 'localhost:5173' },
        { [join(tmpdir(), 'alpha').toLowerCase()]: null }
      ]
    }
  ]

  /**
   * A key with no row above generates no test, and generates it silently.
   *
   * The table is an array, so nothing makes a missing key an error - it simply
   * produces one `it` fewer, in a file that already prints seventy of them. A
   * table like this went stale exactly that way when the content viewer's two
   * wrapping keys landed: both were validated, neither was probed, and the only
   * thing that noticed was a boolean buried in a check that takes minutes to
   * reach. This one cannot be a `Record<keyof AppSettings, ...>`, which would
   * fail to compile, so it is asserted instead - and here, where it costs a
   * second.
   */
  it('has a case for every key of AppSettings', () => {
    expect(cases.map((entry) => entry.key).sort()).toEqual(Object.keys(DEFAULT_SETTINGS).sort())
  })

  for (const { key, good, bad } of cases) {
    it(`accepts every valid ${key} and rejects the rest`, () => {
      for (const value of good) {
        expect(validateSetting(key, value)).toBeNull()
        expect(() => writeSetting(store, key, value as never)).not.toThrow()
        expect(readSettings(store)[key]).toEqual(value)
      }

      for (const value of bad) {
        expect(validateSetting(key, value)).toContain(key)
        expect(() => writeSetting(store, key, value as never)).toThrow(SettingsValidationError)
      }
    })
  }

  it('leaves the stored value untouched when a write is rejected', () => {
    writeSetting(store, 'theme', 'dark')

    expect(() => writeSetting(store, 'theme', 'purple' as never)).toThrow(SettingsValidationError)
    expect(readSettings(store).theme).toBe('dark')

    const row = store.raw.prepare("SELECT value FROM app_settings WHERE key = 'theme'").get()
    expect((row as { value: string }).value).toBe('"dark"')
  })

  it('applies a patch as one edit: one bad key writes none of them', () => {
    writeSettings(store, { theme: 'dark', terminalCursorStyle: 'bar' })

    expect(() =>
      writeSettings(store, { theme: 'light', terminalCursorStyle: 'square' as never })
    ).toThrow(SettingsValidationError)

    expect(readSettings(store)).toMatchObject({ theme: 'dark', terminalCursorStyle: 'bar' })
  })

  it('names every problem in the patch, not just the first', () => {
    let thrown: SettingsValidationError | null = null
    try {
      writeSettings(store, { theme: 'purple' as never, backendPaths: { 'claude-code': 'claude' } })
    } catch (err) {
      thrown = err as SettingsValidationError
    }

    expect(thrown?.problems).toHaveLength(2)
    expect(thrown?.message).toContain('theme')
    expect(thrown?.message).toContain('backendPaths')
  })

  it('still ignores keys it does not recognise rather than rejecting the patch', () => {
    const after = writeSettings(store, {
      theme: 'light',
      // A key from a build that is not this one. Tolerated on the way in for
      // the same reason `readSettings` tolerates it on the way out.
      somethingLater: 'whatever'
    } as never)

    expect(after.theme).toBe('light')
    expect(store.raw.prepare("SELECT * FROM app_settings WHERE key = 'somethingLater'").get()).toBe(
      undefined
    )
  })

  it('accepts a settings object read straight back out of the database', () => {
    // The round trip that matters: whatever `readSettings` returns has to be
    // writable again, or a surface that reads, edits one field and writes the
    // whole object back would be rejected for values it never touched.
    writeSettings(store, {
      theme: 'dark',
      themeDark: 'graphite',
      themeLight: 'daylight',
      paneGap: 12,
      cornerRadius: 8,
      density: 'comfortable',
      accentColor: null,
      messageColor: null,
      scanRoots: [dir],
      pinnedProjects: [join(dir, 'alpha')],
      windowBounds: { width: 1280, height: 820, x: 40, y: 60 },
      paneLayout: {
        root: { panes: [{ kind: 'project', path: dir }, { kind: 'settings' }], activeId: 'settings' },
        focused: 0
      },
      firstRunCompletedAt: '2026-08-11T09:00:00.000Z',
      backendPaths: { 'claude-code': join(dir, 'claude.exe') },
      terminalFontFamily: 'Cascadia Mono',
      terminalFontSize: 12,
      terminalTextSmoothing: 'gray',
      terminalCursorStyle: 'underline',
      terminalCursorBlink: false,
      terminalScrollback: 50_000,
      terminalShell: join(dir, 'cmd.exe'),
      filesWrap: true,
      panelKey: 'Ctrl+KeyB',
      nextSessionKey: 'Alt+ArrowDown',
      previousSessionKey: 'Alt+ArrowUp',
      speechKey: 'F9',
      speechMicrophone: 'Desk microphone',
      railHidden: ['artifacts'],
      transcriptArchiveMaxBytes: 512 * 1024 * 1024,
      updateCheck: true,
      reachAnywhere: true,
      sharePages: true,
      speech: true,
      speechCleanup: true,
      speechWords: [{ word: 'Trackr', heard: ['tracker'], what: null }],
      localModelFolders: [join(dir, 'models')],
      localModelCard: 'none',
      localModelMemoryLimit: 8_589_934_592,
      localModelProgramFolder: join(dir, 'programs'),
      localModelProgram: join(dir, 'llama-server'),
      localModelServers: ['http://10.0.0.4:11434'],
      localModelPreset: join(dir, 'models.ini'),
      reachSshPort: 2222,
      reachRelay: 'https://relay.example',
      pushRelay: 'https://push.example',
      notifyDefault: 'needsMe',
      notifyFromComputer: true,
      newSessionView: 'chat',
      browserReach: 'local',
      browserSearch: 'duckduckgo',
      browserMcp: false,
      browserMcpLocalOnly: true,
      restoreWithoutAsking: true,
      browserProjectUrls: { [join(dir, 'alpha').toLowerCase()]: 'http://localhost:5173/' },
      sessionMcp: false,
      desktopMcp: false,
      artifacts: false,
      sessionAgents: false,
      agentChildrenPerParent: 6,
      agentSessionsPerHost: 12,
      agentDepth: 3,
      agentStartsPerParent: 20,
      agentCommandsPerParent: 3,
      defaultBackend: 'codex',
      quitSessions: { local: 'keep' },
      hosts: [{ id: 'h1', name: 'build-box', transport: { kind: 'ssh', target: 'you@build-box' } }],
      profilesCopiedToHostAt: null,
      pluginsCopiedToHostAt: null,
      walkthrough: null
    })

    expect(() => writeSettings(store, readSettings(store))).not.toThrow()
    expect(readSettings(store)).toEqual(DEFAULT_SETTINGS_SHAPE(dir))
  })
})

/** What the round-trip test above expects, spelled out away from the writer. */
const DEFAULT_SETTINGS_SHAPE = (dir: string): typeof DEFAULT_SETTINGS => ({
  theme: 'dark',
  themeDark: 'graphite',
  themeLight: 'daylight',
  paneGap: 12,
  cornerRadius: 8,
  density: 'comfortable',
  accentColor: null,
  messageColor: null,
  scanRoots: [dir],
  pinnedProjects: [join(dir, 'alpha')],
  windowBounds: { width: 1280, height: 820, x: 40, y: 60 },
  paneLayout: {
    root: { panes: [{ kind: 'project', path: dir }, { kind: 'settings' }], activeId: 'settings' },
    focused: 0
  },
  firstRunCompletedAt: '2026-08-11T09:00:00.000Z',
  backendPaths: { 'claude-code': join(dir, 'claude.exe') },
  terminalFontFamily: 'Cascadia Mono',
  terminalFontSize: 12,
  terminalTextSmoothing: 'gray',
  terminalCursorStyle: 'underline',
  terminalCursorBlink: false,
  terminalScrollback: 50_000,
  terminalShell: join(dir, 'cmd.exe'),
  filesWrap: true,
  panelKey: 'Ctrl+KeyB',
  nextSessionKey: 'Alt+ArrowDown',
  previousSessionKey: 'Alt+ArrowUp',
  speechKey: 'F9',
  speechMicrophone: 'Desk microphone',
  railHidden: ['artifacts'],
  transcriptArchiveMaxBytes: 512 * 1024 * 1024,
  updateCheck: true,
  reachAnywhere: true,
  sharePages: true,
  speech: true,
  speechCleanup: true,
  speechWords: [{ word: 'Trackr', heard: ['tracker'], what: null }],
  localModelFolders: [join(dir, 'models')],
  localModelCard: 'none',
  localModelMemoryLimit: 8_589_934_592,
  localModelProgramFolder: join(dir, 'programs'),
  localModelProgram: join(dir, 'llama-server'),
  localModelServers: ['http://10.0.0.4:11434'],
  localModelPreset: join(dir, 'models.ini'),
  reachSshPort: 2222,
  reachRelay: 'https://relay.example',
  pushRelay: 'https://push.example',
  notifyDefault: 'needsMe',
  notifyFromComputer: true,
  browserReach: 'local',
  browserSearch: 'duckduckgo',
  browserMcp: false,
  browserMcpLocalOnly: true,
  restoreWithoutAsking: true,
  browserProjectUrls: { [join(dir, 'alpha').toLowerCase()]: 'http://localhost:5173/' },
  sessionMcp: false,
  desktopMcp: false,
  artifacts: false,
  sessionAgents: false,
  agentChildrenPerParent: 6,
  agentSessionsPerHost: 12,
  agentDepth: 3,
  agentStartsPerParent: 20,
  agentCommandsPerParent: 3,
  defaultBackend: 'codex',
  quitSessions: { local: 'keep' },
  hosts: [{ id: 'h1', name: 'build-box', transport: { kind: 'ssh', target: 'you@build-box' } }],
  profilesCopiedToHostAt: null,
  pluginsCopiedToHostAt: null,
  walkthrough: null,
  noticesSeen: {},
  newSessionView: 'chat',
  sessionViews: {},
  chatSideHidden: false
})

describe('pinned projects', () => {
  const a = 'C:\\Repos\\Api'
  const b = 'C:\\Repos\\web'

  it('matches a path however it was spelled', () => {
    // Windows paths are case-insensitive, and the two places this list meets
    // the tree - the Pinned section and the workspace group a pinned project is
    // *left out* of - both compare with `toLowerCase`. If this did not, a pin
    // written in one casing would print the project twice.
    expect(isProjectPinned([a], 'c:\\repos\\api')).toBe(true)
    expect(isProjectPinned(['c:\\repos\\api'], a)).toBe(true)
    expect(isProjectPinned([a], 'C:\\Repos\\Api2')).toBe(false)
    expect(isProjectPinned([], a)).toBe(false)
  })

  it('adds and removes, sorted, so the value does not depend on click order', () => {
    expect(withProjectPinned([], b, true)).toEqual([b])
    expect(withProjectPinned([b], a, true)).toEqual([a, b])
    expect(withProjectPinned([a, b], a, false)).toEqual([b])
  })

  it('never leaves a second spelling of the same project behind', () => {
    expect(withProjectPinned([a], 'c:\\repos\\api', false)).toEqual([])
    expect(withProjectPinned([a], 'c:\\repos\\api', true)).toEqual(['c:\\repos\\api'])
  })

  it('leaves the list it was given alone', () => {
    const held = [a]
    expect(withProjectPinned(held, b, true)).toEqual([a, b])
    expect(held).toEqual([a])
  })

  it('produces a list the validator accepts', () => {
    // The toggle and the validator have to agree about what a set is: a helper
    // that could produce two spellings would build a value nothing can write.
    // Absolute on this OS, which the validator asks of every path.
    let held: string[] = []
    for (const path of ['/Repos/Api', '/Repos/web', '/repos/api', '/Repos/WEB'].map((p) => resolve(p))) {
      held = withProjectPinned(held, path, true)
      expect(validateSetting('pinnedProjects', held)).toBeNull()
    }
    expect(held).toHaveLength(2)
  })
})

/**
 * The session log an earlier version wrote while it ran sessions in the desktop's
 * own process. Nothing writes it now; a row it left claiming to be running is
 * marked lost once, at the next start, and the rest stay as they were.
 */
describe('session log left by an earlier version', () => {
  const row = (values: Partial<typeof sessions.$inferInsert> & { name: string }): number =>
    store.db
      .insert(sessions)
      .values({ cwd: dir, argv: [], status: 'running', ...values })
      .returning({ id: sessions.id })
      .get().id
  interface Outcome {
    status: string
    endedAt: string | null
    durationMs: number | null
    exitCode: number | null
  }
  const outcome = (id: number): Outcome =>
    store.raw
      .prepare(
        'SELECT status, ended_at AS endedAt, duration_ms AS durationMs, exit_code AS exitCode FROM sessions WHERE id = ?'
      )
      .get(id) as Outcome

  it('marks sessions left running as lost, with no guessed end, and leaves an ended one as it was', () => {
    const alive = row({ name: 'alpha' })
    const ended = row({ name: 'beta', status: 'exited', exitCode: 0 })

    expect(reconcileRunningSessions(store).map((lost) => lost.record.id)).toEqual([alive])
    expect(outcome(alive)).toEqual({ status: 'lost', endedAt: null, durationMs: null, exitCode: null })
    expect(outcome(ended)).toMatchObject({ status: 'exited', exitCode: 0 })
  })

  it('hands back what it reconciled, with the conversation each was last in and its mode, once', () => {
    row({ name: 'plain', claudeSessionId: 'c-plain' })
    const cleared = row({
      name: 'cleared',
      claudeSessionId: 'c-first',
      lastClaudeSessionId: 'c-after-clear',
      permissionMode: 'plan'
    })
    row({ name: 'old row' })

    const lost = reconcileRunningSessions(store)
    expect(lost.map((l) => [l.record.name, l.conversationId, l.permissionMode])).toEqual([
      ['plain', 'c-plain', null],
      ['cleared', 'c-after-clear', 'plan'],
      ['old row', null, null]
    ])
    expect(lost[1]?.record).toMatchObject({ id: cleared, status: 'lost', claudeSessionId: 'c-first' })
    // Once each: the next start finds nothing claiming to run.
    expect(reconcileRunningSessions(store)).toEqual([])
  })

  it('reads a permission mode it does not know as none', () => {
    row({ name: 'a', permissionMode: 'yolo' })
    expect(reconcileRunningSessions(store)[0]?.permissionMode).toBeNull()
  })

  it('keeps the label a lost tab had, so it is still called what the user named it', () => {
    row({ name: 'alpha', label: 'PR review' })
    const [lost] = reconcileRunningSessions(store)
    expect(lost?.record).toMatchObject({ name: 'alpha', label: 'PR review' })
    expect(sessionLabel(lost!.record)).toBe('PR review')
  })
})
