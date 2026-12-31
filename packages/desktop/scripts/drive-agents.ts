// The agents a `pnpm dev --drive` window runs: the fakes in `test/fake-agents`,
// never a real agent.
//
// A driven window is one an agent clicks through, and a session it starts, a
// restore, a History resume or an agent-started child would otherwise run the
// real `claude` and spend the user's account on it. So each fake is written as
// a program under the dev run's own folder and chosen in the dev database,
// after its copy from the installed app and on every launch, with the carry
// of host settings asked for again: main's first connect carries that choice
// to the dev host before anything can launch, and the host starts a chosen
// program as given, never one it finds by name.
//
// Claude Code's config folder moves with it (`CLAUDE_CONFIG_DIR`), to a folder
// beside the fakes, so what the fake writes (its session records, history and
// transcripts) never lands in the real `~/.claude`. That folder starts with
// the onboarding record a signed-in CLI leaves, which is all the desktop reads of a
// sign-in, and is kept across launches so a fake conversation can be resumed;
// `--fresh` starts it over.
//
// Codex's config folder moves the same way (`CODEX_HOME`), and its fake
// refuses to run without it, so nothing it writes lands in the real
// `~/.codex`. The fake is written in npm's layout, as the real one is
// installed.
//
// Antigravity's state root moves the same way (`FLOTI_ANTIGRAVITY_STATE_DIR`,
// which the host passes to every run of agy), and its fake refuses to run
// without it, so nothing it writes lands in the real `~/.gemini`. That root
// starts with the record of agy's finished onboarding, as an agy a person has
// run once leaves it, so its sessions open on its prompt.
//
// Pi's folder moves the same way (`FLOTI_PI_AGENT_DIR`, from which the host
// gives every run of Pi its own variable), and its fake refuses to run without
// it, so nothing it writes lands in the real `~/.pi`. It is written in npm's
// layout too.
//
// OpenCode's folders move the same way (`FLOTI_OPENCODE_DIR`, under which the
// host puts all of them), and its fake refuses to run without it. It is
// written in npm's layout too.
//
// The other fake agent is a second backend, so the launcher's and the profile
// editor's Backend pickers can be walked. Only a host built with the `testkit`
// feature has it (`dev-host.mjs` builds the dev host so), and only where the
// window's environment names its folder in `DRIVE_AGENT_ENV`, beside Claude
// Code's; its program is chosen in the dev database as Claude Code's is.
//
// The carry lands in the dev host's own settings, which live in the dev run's
// folder and outlast the window: every later run in that folder, plain
// `pnpm dev` included, from any checkout, starts the same host database. A
// plain run copies a database that has carried long ago, so it carries
// nothing, and the carry only lays programs over the host's, never takes one
// out. So a plain run takes the fakes out itself (`forgetDriveAgents`), before
// its window opens: every program under the isolated base is a fake some
// `--drive` run chose, since no real agent is installed there.
//
// A dev host outlives its window, and keeps the program each agent launches
// in memory from its start, changed only by a write of its own settings. So
// when one answers, the fakes go through its `settings:write`, as the window's
// own settings writes do; only when none answers (or it refuses this client,
// and the window will start it again) are they taken out of its database, which
// a host reads at start.

import { spawn } from 'node:child_process'
import { existsSync, mkdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, posix, win32 } from 'node:path'
import Database from 'better-sqlite3'
import { HostRefusedError, connectHost } from '../src/main/host/client'
import {
  BRIDGE_EXIT,
  clientFolder,
  closeInput,
  describeExit,
  exitOf,
  flotiBinary,
  hostEnvironment,
  type HostPlaces
} from '../src/main/host/launcher'
import { carryHostSettingsAgain, openStore, settleWalkthrough, writeSettings, type AppSettings } from '@floti/core'
import { FAKE_AGENTS, writeFakeAgent, type FakeBackend } from '../../../test/fake-agents/programs.mjs'

/**
 * The variable that gives a dev host the other fake agent as a second backend,
 * naming the folder it keeps its conversations in (`DRIVE_AGENT_ENV` in the
 * host's `session/env.rs`, which keeps it from every session).
 */
export const DRIVE_AGENT_ENV = 'FLOTI_DRIVE_OTHER_AGENT'

/**
 * The variable that moves Antigravity's state root (`STATE_DIR_ENV` in the
 * host's `agent/antigravity`), which the host passes to every run of agy.
 */
export const ANTIGRAVITY_STATE_ENV = 'FLOTI_ANTIGRAVITY_STATE_DIR'

/**
 * The variable that moves Pi's folder (`AGENT_DIR_ENV` in the host's
 * `agent/pi`), which the host passes to every run of Pi.
 */
export const PI_AGENT_ENV = 'FLOTI_PI_AGENT_DIR'

/**
 * The variable that names other ports to look for the user's model servers at
 * (`PORTS_VAR` in the host's `local_models/servers`). A drive's host looks at
 * none, unless the run was given some: `ollama=11500`, a fake's.
 */
export const MODEL_SERVERS_ENV = 'FLOTI_MODEL_SERVER_PORTS'

/**
 * The variable that moves OpenCode's folders (`DIR_ENV` in the host's
 * `agent/opencode`), which the host passes to every run of OpenCode.
 */
export const OPENCODE_DIR_ENV = 'FLOTI_OPENCODE_DIR'

export interface DriveAgent {
  backend: FakeBackend
  /** The fake's program, chosen in the dev database. */
  program: string
}

export interface DriveAgents {
  agents: DriveAgent[]
  /** Claude Code's config folder for the dev window, beside the fakes. */
  claudeConfigDir: string
  /** The other agent's folder for its conversations, beside the fakes. */
  otherAgentHome: string
  /** Codex's config folder for the dev window, beside the fakes. */
  codexHome: string
  /** Antigravity's state root for the dev window, beside the fakes. */
  antigravityState: string
  /** Pi's folder for the dev window, beside the fakes. */
  piAgentDir: string
  /** The folder OpenCode's own are under for the dev window, beside the fakes. */
  opencodeDir: string
  /** What the dev window's environment gets, so its host and sessions get it too. */
  env: Record<string, string>
}

export interface DriveAgentsOptions {
  /** Start the fakes' folder over, as `--fresh` starts the database over. */
  fresh: boolean
  /** The Node each fake runs under; this one by default. */
  node?: string
  platform?: NodeJS.Platform
}

/**
 * Writes every fake under `<root>/fake-agents` and chooses each in
 * `<dataDir>/desktop.db`, whatever the copied database chose.
 */
export function prepareDriveAgents(root: string, dataDir: string, options: DriveAgentsOptions): DriveAgents {
  const folder = join(root, 'fake-agents')
  if (options.fresh) rmSync(folder, { recursive: true, force: true })
  const bin = join(folder, 'bin')
  const claudeConfigDir = join(folder, 'claude')
  const otherAgentHome = join(folder, 'other-agent')
  const codexHome = join(folder, 'codex')
  const antigravityState = join(folder, 'antigravity')
  const piAgentDir = join(folder, 'pi')
  const opencodeDir = join(folder, 'opencode')
  mkdirSync(bin, { recursive: true })
  mkdirSync(join(antigravityState, 'cache'), { recursive: true })
  mkdirSync(codexHome, { recursive: true })
  mkdirSync(piAgentDir, { recursive: true })
  mkdirSync(opencodeDir, { recursive: true })
  mkdirSync(claudeConfigDir, { recursive: true })
  mkdirSync(otherAgentHome, { recursive: true })

  const onboarding = join(claudeConfigDir, '.claude.json')
  if (!existsSync(onboarding)) {
    writeFileSync(onboarding, JSON.stringify({ hasCompletedOnboarding: true, userID: 'floti-dev-drive' }))
  }
  const agyOnboarding = join(antigravityState, 'cache', 'onboarding.json')
  if (!existsSync(agyOnboarding)) {
    writeFileSync(agyOnboarding, JSON.stringify({ onboardingComplete: true, consumerOnboardingComplete: true }))
  }

  const write = {
    ...(options.node === undefined ? {} : { node: options.node }),
    ...(options.platform === undefined ? {} : { platform: options.platform })
  }
  const backends = Object.keys(FAKE_AGENTS) as FakeBackend[]
  const agents = backends.map((backend) => ({ backend, program: writeFakeAgent(bin, backend, write) }))

  // Each backend's program, chosen in the desktop by its id.
  const patch: Partial<AppSettings> = {
    backendPaths: Object.fromEntries(agents.map(({ backend, program }) => [backend, program]))
  }
  const store = openStore({ file: join(dataDir, 'desktop.db') })
  try {
    // When this open makes the database (`--fresh`), it is the device's first
    // open, not the app's, so it settles what a first start settles: the
    // window then opens on the walkthrough.
    settleWalkthrough(store)
    writeSettings(store, patch)
    // The program is the host's setting: main's next connect carries it there.
    carryHostSettingsAgain(store)
  } finally {
    store.close()
  }

  return {
    agents,
    claudeConfigDir,
    otherAgentHome,
    codexHome,
    antigravityState,
    piAgentDir,
    opencodeDir,
    env: {
      CLAUDE_CONFIG_DIR: claudeConfigDir,
      CODEX_HOME: codexHome,
      [ANTIGRAVITY_STATE_ENV]: antigravityState,
      [PI_AGENT_ENV]: piAgentDir,
      [OPENCODE_DIR_ENV]: opencodeDir,
      [DRIVE_AGENT_ENV]: otherAgentHome,
      [MODEL_SERVERS_ENV]: process.env[MODEL_SERVERS_ENV] ?? 'none'
    }
  }
}

/**
 * The dev host's database under a dev run's data folder: the window gives
 * the host it starts `<dataDir>/host/data` (`hostEnvironment` in
 * `src/main/host/launcher.ts`).
 */
export function devHostDatabase(dataDir: string): string {
  return join(dataDir, 'host', 'data', 'floti.db')
}

/** Whether `program` lies inside `base`, by `platform`'s path rules (Windows' ignore case). */
export function isUnder(base: string, program: string, platform: NodeJS.Platform): boolean {
  const paths = platform === 'win32' ? win32 : posix
  const fold = (path: string): string => (platform === 'win32' ? path.toLowerCase() : path)
  if (!paths.isAbsolute(program)) return false
  const rel = paths.relative(fold(paths.resolve(base)), fold(paths.resolve(program)))
  return rel !== '' && !rel.startsWith('..') && !paths.isAbsolute(rel)
}

/** `paths` without the programs a `--drive` run chose: every one under the isolated base. */
export function withoutDrivePrograms(
  paths: Readonly<Record<string, unknown>>,
  isolatedBase: string,
  platform: NodeJS.Platform
): { kept: Record<string, unknown>; dropped: string[] } {
  const kept: Record<string, unknown> = {}
  const dropped: string[] = []
  for (const [backend, program] of Object.entries(paths)) {
    if (typeof program === 'string' && isUnder(isolatedBase, program, platform)) dropped.push(backend)
    else kept[backend] = program
  }
  return { kept, dropped }
}

/** A dev host's programs, as `settings:read` answers them and `settings:write` replaces them. */
export interface DevHostSettings {
  programs(): Promise<Readonly<Record<string, string | undefined>>>
  choose(programs: Record<string, string>): Promise<void>
  close(): Promise<void>
}

/** The running dev host's settings, or null when none answered or it refused this client. */
export type DevHostReach = () => Promise<DevHostSettings | null>

export interface ForgetOptions {
  /** How the running dev host is reached; `reachDevHost` for a real run. */
  reach: DevHostReach
  platform?: NodeJS.Platform
}

export interface Forgotten {
  /** The backends whose fake program was taken out. */
  dropped: string[]
  /** Whether a running host wrote it, or its database did with no host running. */
  through: 'host' | 'database'
}

/**
 * Takes the fakes a `--drive` run chose out of the dev host's settings in
 * `dataDir`, so a plain dev window's agents are the real ones again: through
 * the running host when one answers, so it launches the real programs from
 * then on, and in its database when none does.
 */
export async function forgetDriveAgents(
  dataDir: string,
  isolatedBase: string,
  { reach, platform = process.platform }: ForgetOptions
): Promise<Forgotten> {
  const host = await reach()
  if (host === null) return { dropped: forgetInDatabase(dataDir, isolatedBase, platform), through: 'database' }
  try {
    const held: Record<string, string> = {}
    for (const [backend, program] of Object.entries(await host.programs())) {
      if (program !== undefined) held[backend] = program
    }
    const { kept, dropped } = withoutDrivePrograms(held, isolatedBase, platform)
    if (dropped.length > 0) await host.choose(kept as Record<string, string>)
    return { dropped, through: 'host' }
  } finally {
    await host.close()
  }
}

export interface DevHostPlace {
  /** The dev run's data folder, whose host this reaches. */
  dataDir: string
  /** The checkout whose `floti` the window runs. */
  repoRoot: string
  /** The desktop's version, for the `hello`. */
  appVersion: string
  env?: NodeJS.ProcessEnv
  platform?: NodeJS.Platform
}

/**
 * The dev host the window would connect to, reached as the window reaches it:
 * `floti bridge` with its client folder and its host's environment. Starts no
 * host. Null when none answered, or one refused this desktop (an older one the
 * window restarts, which then reads its database); throws for any other
 * failure, since a host left unreached could still run the fakes.
 */
export function reachDevHost({
  dataDir,
  repoRoot,
  appVersion,
  env = process.env,
  platform = process.platform
}: DevHostPlace): DevHostReach {
  return async () => {
    const places: HostPlaces = {
      appMode: 'dev',
      dataDir,
      packaged: false,
      resourcesPath: repoRoot,
      repoRoot,
      templatesDir: join(dataDir, 'templates'),
      execPath: process.execPath,
      appPath: join(repoRoot, 'packages', 'desktop')
    }
    const deps = { platform, env, tmpdir, exists: existsSync }
    const binary = flotiBinary(places, deps)
    const child = spawn(binary, ['bridge', clientFolder(places, platform)], {
      env: hostEnvironment(places, deps),
      stdio: ['pipe', 'pipe', 'pipe'],
      windowsHide: true
    })
    const exited = exitOf(child)
    child.stderr.resume()
    try {
      const connection = await connectHost({
        transport: { input: child.stdout, output: child.stdin },
        appVersion,
        browser: false
      })
      return {
        programs: async () => (await connection.request('settings:read', null)).backendPaths,
        choose: async (programs) => {
          await connection.request('settings:write', { backendPaths: programs })
        },
        close: async () => {
          connection.close()
          closeInput(child)
          await exited
        }
      }
    } catch (error) {
      closeInput(child)
      const exit = await exited
      if (error instanceof HostRefusedError) return null
      if (exit.code === BRIDGE_EXIT.unreachable || exit.code === BRIDGE_EXIT.notPinned) return null
      throw new Error(`the dev host could not be reached (${describeExit(exit)})`, { cause: error })
    }
  }
}

/**
 * Takes the fakes out of the dev host's database, for when no host runs.
 * `claudePath` is the row Claude Code's program was kept in before every
 * agent had one, which the host still reads when `backendPaths` is absent.
 * The read and the write are one IMMEDIATE transaction, so a host starting
 * meanwhile cannot make the write fail on a stale snapshot.
 */
function forgetInDatabase(dataDir: string, isolatedBase: string, platform: NodeJS.Platform): string[] {
  const file = devHostDatabase(dataDir)
  if (!existsSync(file)) return []
  const db = new Database(file, { fileMustExist: true, timeout: 5_000 })
  try {
    const read = db.prepare<[string], { value: string }>('SELECT value FROM app_settings WHERE key = ?')
    const parse = (key: string): unknown => {
      const row = read.get(key)
      if (row === undefined) return undefined
      try {
        return JSON.parse(row.value) as unknown
      } catch {
        return undefined
      }
    }
    const forget = db.transaction((): string[] => {
      const dropped: string[] = []
      const paths = parse('backendPaths')
      if (typeof paths === 'object' && paths !== null && !Array.isArray(paths)) {
        const { kept, dropped: gone } = withoutDrivePrograms(paths as Record<string, unknown>, isolatedBase, platform)
        if (gone.length > 0) {
          db.prepare('UPDATE app_settings SET value = ? WHERE key = ?').run(JSON.stringify(kept), 'backendPaths')
          dropped.push(...gone)
        }
      }
      const legacy = parse('claudePath')
      if (typeof legacy === 'string' && isUnder(isolatedBase, legacy, platform)) {
        db.prepare('DELETE FROM app_settings WHERE key = ?').run('claudePath')
        if (!dropped.includes('claude-code')) dropped.push('claude-code')
      }
      return dropped
    })
    return forget.immediate()
  } finally {
    db.close()
  }
}
