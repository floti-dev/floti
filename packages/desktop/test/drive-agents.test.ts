import { execFileSync, execSync } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, relative, isAbsolute } from 'node:path'
import { describe, expect, it } from 'vitest'
import Database from 'better-sqlite3'
import { openStore, readSettings, writeSettings, type AppSettings } from '@floti/core'
import {
  ANTIGRAVITY_STATE_ENV,
  DRIVE_AGENT_ENV,
  MODEL_SERVERS_ENV,
  OPENCODE_DIR_ENV,
  PI_AGENT_ENV,
  type DevHostSettings,
  devHostDatabase,
  forgetDriveAgents,
  isUnder,
  prepareDriveAgents,
  withoutDrivePrograms
} from '../scripts/drive-agents'

/**
 * `pnpm dev --drive` chooses the fake agents in its dev database on every
 * launch, whatever the copy of the installed app's database chose, and keeps
 * what the fakes write under its own folder.
 */

/** A dev run's folder, as `isolate('dev')` lays it out, under the test run's root. */
function devRun(): { root: string; dataDir: string } {
  const root = realpathSync.native(mkdtempSync(join(tmpdir(), 'floti drive-')))
  return { root, dataDir: join(root, 'floti-data') }
}

function settingsIn(dataDir: string): AppSettings {
  const store = openStore({ file: join(dataDir, 'desktop.db') })
  try {
    return readSettings(store)
  } finally {
    store.close()
  }
}

function under(parent: string, child: string): boolean {
  const rel = relative(parent, child)
  return rel !== '' && !rel.startsWith('..') && !isAbsolute(rel)
}

/** What the program answers to `--version`, run as the host would find it on this OS. */
function versionOf(program: string, configDir: string): string {
  const env: NodeJS.ProcessEnv = { ...process.env, CLAUDE_CONFIG_DIR: configDir }
  delete env['FAKE_AGENT_VERSION']
  return process.platform === 'win32'
    ? execSync(`"${program}" --version`, { encoding: 'utf8', env })
    : execFileSync(program, ['--version'], { encoding: 'utf8', env })
}

describe('the agents a driven dev window runs', () => {
  it('chooses the fake claude over the one the copied database chose, under the run folder', () => {
    const { root, dataDir } = devRun()
    const real = join(root, 'elsewhere', 'claude')
    const copied = openStore({ file: join(dataDir, 'desktop.db') })
    try {
      writeSettings(copied, { backendPaths: { 'claude-code': real }, updateCheck: false })
    } finally {
      copied.close()
    }

    const drive = prepareDriveAgents(root, dataDir, { fresh: false })

    expect(drive.agents.map((agent) => agent.backend)).toEqual([
      'claude-code',
      'codex',
      'antigravity',
      'pi',
      'opencode',
      'other-agent'
    ])
    const [claude] = drive.agents
    if (claude === undefined) throw new Error('no fake claude')
    expect(under(join(root, 'fake-agents'), claude.program)).toBe(true)
    const settings = settingsIn(dataDir)
    expect(settings.backendPaths['claude-code']).toBe(claude.program)
    expect(settings.updateCheck).toBe(false)
    expect(versionOf(claude.program, drive.claudeConfigDir)).toBe('2.1.999 (Claude Code)\n')
  })

  it('writes the other agent as a second fake and chooses it, with its folder named to the host', () => {
    const { root, dataDir } = devRun()

    const drive = prepareDriveAgents(root, dataDir, { fresh: false })

    const other = drive.agents.find((agent) => agent.backend === 'other-agent')
    if (other === undefined) throw new Error('no fake other agent')
    expect(under(join(root, 'fake-agents'), other.program)).toBe(true)
    expect(settingsIn(dataDir).backendPaths['other-agent']).toBe(other.program)
    expect(versionOf(other.program, drive.claudeConfigDir)).toBe('other-agent 1.4.0\n')
    expect(under(join(root, 'fake-agents'), drive.otherAgentHome)).toBe(true)
    expect(existsSync(drive.otherAgentHome)).toBe(true)
    expect(drive.env[DRIVE_AGENT_ENV]).toBe(drive.otherAgentHome)
  })

  it("writes Codex in npm's layout with a CODEX_HOME of its own beside the fakes, and chooses it", () => {
    const { root, dataDir } = devRun()

    const drive = prepareDriveAgents(root, dataDir, { fresh: false })

    const codex = drive.agents.find((agent) => agent.backend === 'codex')
    if (codex === undefined) throw new Error('no fake codex')
    expect(under(join(root, 'fake-agents'), codex.program)).toBe(true)
    expect(existsSync(join(root, 'fake-agents', 'bin', 'node_modules', '@openai', 'codex', 'bin', 'codex.js'))).toBe(true)
    expect(settingsIn(dataDir).backendPaths['codex']).toBe(codex.program)
    expect(under(join(root, 'fake-agents'), drive.codexHome)).toBe(true)
    const env: NodeJS.ProcessEnv = { ...process.env, CODEX_HOME: drive.codexHome }
    delete env['FAKE_AGENT_VERSION']
    const version =
      process.platform === 'win32'
        ? execSync(`"${codex.program}" --version`, { encoding: 'utf8', env })
        : execFileSync(codex.program, ['--version'], { encoding: 'utf8', env })
    expect(version).toBe('codex-cli 0.174.0\n')
  })

  it('writes agy with a state root of its own beside the fakes, onboarded, and chooses it', () => {
    const { root, dataDir } = devRun()

    const drive = prepareDriveAgents(root, dataDir, { fresh: false })

    const agy = drive.agents.find((agent) => agent.backend === 'antigravity')
    if (agy === undefined) throw new Error('no fake agy')
    expect(under(join(root, 'fake-agents'), agy.program)).toBe(true)
    expect(settingsIn(dataDir).backendPaths['antigravity']).toBe(agy.program)
    expect(under(join(root, 'fake-agents'), drive.antigravityState)).toBe(true)
    expect(JSON.parse(readFileSync(join(drive.antigravityState, 'cache', 'onboarding.json'), 'utf8'))).toEqual({
      onboardingComplete: true,
      consumerOnboardingComplete: true
    })
    const env: NodeJS.ProcessEnv = { ...process.env, [ANTIGRAVITY_STATE_ENV]: drive.antigravityState }
    delete env['FAKE_AGENT_VERSION']
    const version =
      process.platform === 'win32'
        ? execSync(`"${agy.program}" --version`, { encoding: 'utf8', env })
        : execFileSync(agy.program, ['--version'], { encoding: 'utf8', env })
    expect(version).toBe('1.6.0\n')
  })

  it("writes Pi in npm's layout with a folder of its own beside the fakes, and chooses it", () => {
    const { root, dataDir } = devRun()

    const drive = prepareDriveAgents(root, dataDir, { fresh: false })

    const pi = drive.agents.find((agent) => agent.backend === 'pi')
    if (pi === undefined) throw new Error('no fake pi')
    expect(under(join(root, 'fake-agents'), pi.program)).toBe(true)
    const own = join(root, 'fake-agents', 'bin', 'node_modules', '@earendil-works', 'pi-coding-agent')
    expect(existsSync(join(own, 'dist', 'bundle', 'cli.js'))).toBe(true)
    expect(settingsIn(dataDir).backendPaths['pi']).toBe(pi.program)
    expect(under(join(root, 'fake-agents'), drive.piAgentDir)).toBe(true)
    expect(existsSync(drive.piAgentDir)).toBe(true)
    const env: NodeJS.ProcessEnv = { ...process.env, [PI_AGENT_ENV]: drive.piAgentDir }
    delete env['FAKE_AGENT_VERSION']
    const version =
      process.platform === 'win32'
        ? execSync(`"${pi.program}" --version`, { encoding: 'utf8', env })
        : execFileSync(pi.program, ['--version'], { encoding: 'utf8', env })
    expect(version).toBe('1.12.0\n')
  })

  it('gives Claude Code a signed-in config folder of its own beside the fakes', () => {
    const { root, dataDir } = devRun()

    const drive = prepareDriveAgents(root, dataDir, { fresh: false })

    expect(under(join(root, 'fake-agents'), drive.claudeConfigDir)).toBe(true)
    expect(drive.env).toEqual({
      CLAUDE_CONFIG_DIR: drive.claudeConfigDir,
      CODEX_HOME: drive.codexHome,
      [ANTIGRAVITY_STATE_ENV]: drive.antigravityState,
      [PI_AGENT_ENV]: drive.piAgentDir,
      [OPENCODE_DIR_ENV]: drive.opencodeDir,
      [DRIVE_AGENT_ENV]: drive.otherAgentHome,
      [MODEL_SERVERS_ENV]: 'none'
    })
    expect(JSON.parse(readFileSync(join(drive.claudeConfigDir, '.claude.json'), 'utf8'))).toMatchObject({
      hasCompletedOnboarding: true
    })
  })

  it('chooses the fakes in a first-run database it makes itself', () => {
    const { root, dataDir } = devRun()

    const drive = prepareDriveAgents(root, dataDir, { fresh: true })

    expect(settingsIn(dataDir).backendPaths['claude-code']).toBe(drive.agents[0]?.program)
  })

  it('leaves the walkthrough started in a first-run database it makes', () => {
    const { root, dataDir } = devRun()

    prepareDriveAgents(root, dataDir, { fresh: true })

    const settings = settingsIn(dataDir)
    expect(settings.walkthrough).not.toBeNull()
  })

  it('keeps what the fakes wrote across launches, and starts it over when fresh', () => {
    const { root, dataDir } = devRun()
    const first = prepareDriveAgents(root, dataDir, { fresh: false })
    const transcript = join(first.claudeConfigDir, 'projects', 'p', 'conversation.jsonl')
    mkdirSync(join(first.claudeConfigDir, 'projects', 'p'), { recursive: true })
    writeFileSync(transcript, '{}\n')

    const again = prepareDriveAgents(root, dataDir, { fresh: false })
    expect(again.claudeConfigDir).toBe(first.claudeConfigDir)
    expect(existsSync(transcript)).toBe(true)
    expect(settingsIn(dataDir).backendPaths['claude-code']).toBe(again.agents[0]?.program)

    prepareDriveAgents(root, dataDir, { fresh: true })
    expect(existsSync(transcript)).toBe(false)
    expect(existsSync(join(first.claudeConfigDir, '.claude.json'))).toBe(true)
  })
})

/**
 * The dev host's settings outlast a `--drive` window and are the same for a
 * plain `pnpm dev` in the same folder, from any checkout. A plain run takes
 * the fakes back out of them before its window opens.
 */
describe('the agents a plain dev window runs after a driven one', () => {
  /** An isolated base with a dev run's folder in it, as `isolate('dev')` lays it out. */
  function isolatedDevRun(): { base: string; root: string; dataDir: string } {
    const base = realpathSync.native(mkdtempSync(join(tmpdir(), 'floti dev base-')))
    const root = join(base, 'dev')
    return { base, root, dataDir: join(root, 'floti-data') }
  }

  /** The dev host's database, holding `rows` in its `app_settings` as the host writes them. */
  function hostDatabase(dataDir: string, rows: Record<string, unknown>): string {
    const file = devHostDatabase(dataDir)
    mkdirSync(join(file, '..'), { recursive: true })
    const db = new Database(file)
    try {
      db.exec(
        "CREATE TABLE app_settings (key text PRIMARY KEY NOT NULL, value text NOT NULL, updated_at text DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')) NOT NULL)"
      )
      const insert = db.prepare('INSERT INTO app_settings (key, value) VALUES (?, ?)')
      for (const [key, value] of Object.entries(rows)) insert.run(key, JSON.stringify(value))
    } finally {
      db.close()
    }
    return file
  }

  /** No dev host answers: the database is the one to change. */
  const NO_HOST = { reach: () => Promise.resolve(null) }

  /** A running dev host holding `programs`, recording what it was asked to choose and whether it was let go. */
  function runningHost(programs: Record<string, string>): {
    reach: () => Promise<DevHostSettings>
    chosen: Array<Record<string, string>>
    closed: () => boolean
  } {
    const chosen: Array<Record<string, string>> = []
    let closed = false
    const host: DevHostSettings = {
      programs: () => Promise.resolve(programs),
      choose: (next) => {
        chosen.push(next)
        return Promise.resolve()
      },
      close: () => {
        closed = true
        return Promise.resolve()
      }
    }
    return { reach: () => Promise.resolve(host), chosen, closed: () => closed }
  }

  function hostRows(dataDir: string): Record<string, unknown> {
    const db = new Database(devHostDatabase(dataDir), { readonly: true })
    try {
      const rows = db.prepare<[], { key: string; value: string }>('SELECT key, value FROM app_settings').all()
      return Object.fromEntries(rows.map((row) => [row.key, JSON.parse(row.value) as unknown]))
    } finally {
      db.close()
    }
  }

  it("takes out every fake a driven run's carry left in the dev host, and keeps a real program", async () => {
    const { base, root, dataDir } = isolatedDevRun()
    const drive = prepareDriveAgents(root, dataDir, { fresh: false })
    const real = join(tmpdir(), 'agents', 'real-claude.exe')
    // What the carry leaves the dev host: the fakes, laid over what it kept.
    hostDatabase(dataDir, {
      backendPaths: {
        ...Object.fromEntries(drive.agents.map(({ backend, program }) => [backend, program])),
        'claude-code': drive.agents[0]?.program,
        'my-agent': real
      },
      updateCheck: false
    })

    const { dropped, through } = await forgetDriveAgents(dataDir, base, NO_HOST)

    expect(dropped.sort()).toEqual(['antigravity', 'claude-code', 'codex', 'opencode', 'other-agent', 'pi'])
    expect(through).toBe('database')
    expect(hostRows(dataDir)).toEqual({ backendPaths: { 'my-agent': real }, updateCheck: false })
    expect((await forgetDriveAgents(dataDir, base, NO_HOST)).dropped).toEqual([])
  })

  it("takes out a fake from another checkout's run whose program is gone", async () => {
    const { base, dataDir } = isolatedDevRun()
    const gone = join(base, 'dev', 'fake-agents', 'bin', 'claude.cmd')
    hostDatabase(dataDir, { backendPaths: { 'claude-code': gone } })

    expect((await forgetDriveAgents(dataDir, base, NO_HOST)).dropped).toEqual(['claude-code'])
    expect(hostRows(dataDir)).toEqual({ backendPaths: {} })
  })

  it("takes out Claude Code's program kept in the row from before every agent had one", async () => {
    const { base, dataDir } = isolatedDevRun()
    hostDatabase(dataDir, { claudePath: join(base, 'dev-2', 'fake-agents', 'bin', 'claude.cmd') })

    expect((await forgetDriveAgents(dataDir, base, NO_HOST)).dropped).toEqual(['claude-code'])
    expect(hostRows(dataDir)).toEqual({})
  })

  it('changes nothing in a dev host that chose no fake', async () => {
    const { base, dataDir } = isolatedDevRun()
    const real = join(tmpdir(), 'agents', 'claude.exe')
    hostDatabase(dataDir, { backendPaths: { 'claude-code': real }, claudePath: real })

    expect((await forgetDriveAgents(dataDir, base, NO_HOST)).dropped).toEqual([])
    expect(hostRows(dataDir)).toEqual({ backendPaths: { 'claude-code': real }, claudePath: real })
  })

  it('makes no database for a dev host that has never run', async () => {
    const { base, dataDir } = isolatedDevRun()

    expect((await forgetDriveAgents(dataDir, base, NO_HOST)).dropped).toEqual([])
    expect(existsSync(devHostDatabase(dataDir))).toBe(false)
  })

  it('tells a running dev host through its own settings write, and leaves its database to it', async () => {
    const { base, root, dataDir } = isolatedDevRun()
    const drive = prepareDriveAgents(root, dataDir, { fresh: false })
    const real = join(tmpdir(), 'agents', 'real-codex.exe')
    const held = { ...Object.fromEntries(drive.agents.map(({ backend, program }) => [backend, program])), codex: real }
    hostDatabase(dataDir, { backendPaths: held })
    const host = runningHost(held)

    const forgotten = await forgetDriveAgents(dataDir, base, { reach: host.reach })

    expect(forgotten).toEqual({ dropped: ['claude-code', 'antigravity', 'pi', 'opencode', 'other-agent'], through: 'host' })
    expect(host.chosen).toEqual([{ codex: real }])
    expect(host.closed()).toBe(true)
    expect(hostRows(dataDir)).toEqual({ backendPaths: held })
  })

  it('asks a running dev host that chose no fake for nothing', async () => {
    const { base } = isolatedDevRun()
    const host = runningHost({ 'claude-code': join(tmpdir(), 'agents', 'claude.exe') })

    expect(await forgetDriveAgents(join(base, 'dev', 'floti-data'), base, { reach: host.reach })).toEqual({
      dropped: [],
      through: 'host'
    })
    expect(host.chosen).toEqual([])
    expect(host.closed()).toBe(true)
  })

  it('counts a program as a fake only inside the isolated base, by each OS\'s path rules', () => {
    const base = 'C:\\Users\\me\\AppData\\Local\\Floti Dev'
    expect(isUnder(base, 'c:\\users\\ME\\appdata\\local\\floti dev\\dev\\fake-agents\\bin\\claude.cmd', 'win32')).toBe(true)
    expect(isUnder(base, 'C:\\Users\\me\\AppData\\Local\\Floti Dev2\\claude.cmd', 'win32')).toBe(false)
    expect(isUnder(base, 'C:\\Users\\me\\AppData\\Local\\Floti\\bin\\claude.exe', 'win32')).toBe(false)
    expect(isUnder(base, 'claude.cmd', 'win32')).toBe(false)
    expect(isUnder(base, base, 'win32')).toBe(false)
    const linux = '/home/me/.local/share/floti-dev'
    expect(isUnder(linux, '/home/me/.local/share/floti-dev/dev/fake-agents/bin/claude', 'linux')).toBe(true)
    expect(isUnder(linux, '/home/me/.local/share/FLOTI-DEV/dev/fake-agents/bin/claude', 'linux')).toBe(false)
    expect(
      withoutDrivePrograms({ 'claude-code': `${linux}/dev/fake-agents/bin/claude`, codex: '/usr/bin/codex' }, linux, 'linux')
    ).toEqual({ kept: { codex: '/usr/bin/codex' }, dropped: ['claude-code'] })
  })
})
