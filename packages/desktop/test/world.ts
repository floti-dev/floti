import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import {
  createProfile,
  openStore,
  writeSettings,
  type AppSettings,
  type Profile,
  type ProfileDraft
} from '@floti/core'
import { writeFakeAgent } from '../../../test/fake-agents/programs.mjs'

/**
 * A machine of the desktop's own for one test: a home directory with its own
 * `.claude`, a fake `claude`, two git projects, and a data
 * directory for the app. Nothing in it touches the network, a real `~/.claude`,
 * a real CLI or the installed app.
 *
 * The root has a space in it on purpose: paths with spaces are where quoting
 * breaks, on every OS.
 */
export interface World {
  root: string
  /** `USERPROFILE` for anything launched into this world. */
  home: string
  /** `<home>/.claude`, Claude Code's directory. */
  claudeDir: string
  /** `PORTABLE_EXECUTABLE_DIR`: the app keeps its data under `<portableDir>/floti-data`. */
  portableDir: string
  dataDir: string
  projectsDir: string
  projects: { alpha: string; beta: string }
  /** The fake `claude`: a `.cmd` shim on Windows, like an npm install, and an executable script elsewhere. */
  claude: string
  /** The environment for any process that belongs to this world. */
  env: Record<string, string>
}

/**
 * What the fake `claude` (`test/fake-agents/claude-code.mjs`) writes about
 * itself, one file per run: the run-log shape every fake agent shares, plus
 * the fields of its own after `received`.
 */
export interface FakeClaudeLog {
  backend: 'claude-code'
  pid: number
  argv: string[]
  cwd: string
  /** Each settings source it loaded, in load order; `path` is null for inline JSON. */
  settings: { source: string; path: string | null; value: unknown }[]
  /** Every instruction file it loaded, outermost first. */
  instructionFiles: string[]
  /** What `--append-system-prompt-file` held, or null. */
  composedInstructions: string | null
  /** The prompt it was started with, or null. */
  openingPrompt: string | null
  /** The MCP servers its `--mcp-config` files named. */
  mcpServers: Record<string, unknown>
  /** The conversation the run began in. */
  sessionId: string
  /** The conversation it is in now, which a `/clear` moves. */
  current: string
  resumed: boolean
  /** Every tool `--allowedTools` allows without asking. */
  allowedTools: string[]
  /** `FLOTI_LAUNCH_DIR`: the launch folder whose `rules.json` `floti hook` reads, or null. */
  launchDir: string | null
  received: string[]
  resized: { cols: number; rows: number }[]
  /** SGR mouse reports (`ESC [ < b ; x ; y M|m`) it was sent, after `/links` asked for them. */
  mouse: string[]
  /**
   * Every `/report` it made to the family, as `{ state, text, isError, answer, progress }`;
   * `isError` and `answer` are null while the call is out.
   */
  reports: { state: string; text: string; isError: boolean | null; answer: string | null; progress: number }[]
  exitCode: number | null
}

/** The repository root, found from wherever the test runner started. */
export function repoRoot(): string {
  let dir = process.cwd()
  while (!existsSync(join(dir, 'pnpm-workspace.yaml'))) {
    const parent = dirname(dir)
    if (parent === dir) throw new Error(`no pnpm-workspace.yaml above ${process.cwd()}`)
    dir = parent
  }
  return dir
}

/**
 * The file in a world's root that names the test process owning it. Every
 * fake agent started in the world (`test/fake-agents/common.mjs`, which spells
 * the name too) finds it from its config folder up and exits once that
 * process is gone, so a fake whose test crashed or was killed does not run on.
 */
export const FAKE_AGENT_OWNER_FILE = 'test-owner'

/** Variables from the machine running the tests that must not reach the world. */
const LEAKY = /^(ANTHROPIC_|CLAUDE|GH_|GITHUB_|ELECTRON_RUN_AS_NODE$|PORTABLE_EXECUTABLE_DIR$)/i

/**
 * A new world in the temp folder, which in a vitest run is the run's root
 * (`test/run-root.ts`), so the run removes it when it ends even if this test
 * never reaches `disposeWorld`. It is owned by this process: its fake agents
 * exit once this process is gone.
 */
export function createWorld(): World {
  // Real path: on macOS the temporary folder is reached through /var, a link to
  // /private/var, and a process's own cwd always names the real one.
  const root = realpathSync.native(mkdtempSync(join(tmpdir(), 'floti world-')))
  writeFileSync(join(root, FAKE_AGENT_OWNER_FILE), String(process.pid))
  const home = join(root, 'home')
  const claudeDir = join(home, '.claude')
  const portableDir = join(root, 'app')
  const projectsDir = join(root, 'projects')
  const bin = join(root, 'bin')
  for (const dir of [claudeDir, portableDir, projectsDir, bin]) mkdirSync(dir, { recursive: true })

  // Signed in as far as the desktop can tell: it reads only that onboarding finished.
  writeFileSync(join(home, '.claude.json'), JSON.stringify({ hasCompletedOnboarding: true, userID: 'floti-tests' }))

  const claude = writeFakeAgent(bin, 'claude-code')

  const env: Record<string, string> = {}
  for (const [key, value] of Object.entries(process.env)) {
    if (value !== undefined && !LEAKY.test(key)) env[key] = value
  }
  // Its host asks no model server of the user's (`PORTS_VAR` in the host's `local_models/servers`).
  Object.assign(env, { USERPROFILE: home, HOME: home, PORTABLE_EXECUTABLE_DIR: portableDir, FLOTI_MODEL_SERVER_PORTS: 'none' })

  const alpha = gitProject(join(projectsDir, 'alpha'), 'main')
  const beta = gitProject(join(projectsDir, 'beta'), 'feature/beta')

  return {
    root,
    home,
    claudeDir,
    portableDir,
    dataDir: join(portableDir, 'floti-data'),
    projectsDir,
    projects: { alpha, beta },
    claude,
    env
  }
}

function gitProject(dir: string, branch: string): string {
  mkdirSync(dir, { recursive: true })
  writeFileSync(join(dir, 'README.md'), `# ${branch}\n`)
  const git = (...args: string[]): void => {
    execFileSync('git', args, { cwd: dir, stdio: 'ignore' })
  }
  git('init', '-q', '-b', branch)
  git('-c', 'user.name=Floti Tests', '-c', 'user.email=tests@floti.invalid', 'add', '.')
  git('-c', 'user.name=Floti Tests', '-c', 'user.email=tests@floti.invalid', 'commit', '-q', '-m', 'init')
  return dir
}

/**
 * The file in a local host's data folder that makes a `floti` built with the
 * `testkit` feature, as `pnpm test:e2e` builds it, seal plugin secrets with a
 * key file beside it (`crates/host/src/plugins/secrets/seal.rs`). A test never
 * touches the user's Keychain, Secret Service or other credential store.
 */
export const HOST_TEST_SEAL_MARKER = 'floti-test-secret-seal'

/** Where the host the desktop starts for a world keeps its data. */
export const hostDataOf = (world: World): string => join(world.dataDir, 'host', 'data')

/**
 * The settings a world starts with: its projects folder scanned, its fake
 * `claude` chosen, first run done, and the update check off so nothing goes to
 * the network. Written through the app's own store, before the app opens it;
 * the ones a host keeps are carried to the world's host on the app's first
 * connect.
 * The host's data folder is marked to seal inside itself, so no host a test
 * starts reaches a credential store.
 */
export function seedSettings(world: World, patch: Partial<AppSettings> = {}): void {
  mkdirSync(hostDataOf(world), { recursive: true })
  writeFileSync(join(hostDataOf(world), HOST_TEST_SEAL_MARKER), 'key-file')
  const store = openStore({ file: join(world.dataDir, 'desktop.db') })
  try {
    writeSettings(store, {
      scanRoots: [world.projectsDir],
      backendPaths: { 'claude-code': world.claude },
      updateCheck: false,
      firstRunCompletedAt: new Date().toISOString(),
      ...patch
    })
  } finally {
    store.close()
  }
}

/** A saved profile, written through the app's own store before the app opens it. */
export function seedProfile(world: World, draft: ProfileDraft): Profile {
  const store = openStore({ file: join(world.dataDir, 'desktop.db') })
  try {
    return createProfile(store, draft)
  } finally {
    store.close()
  }
}

export function fakeClaudeLogs(world: World): FakeClaudeLog[] {
  const dir = join(world.claudeDir, 'fake-agent')
  if (!existsSync(dir)) return []
  return readdirSync(dir)
    .filter((name) => name.endsWith('.json'))
    .map((name) => JSON.parse(readFileSync(join(dir, name), 'utf8')) as FakeClaudeLog)
}

/**
 * Removes the world. It holds no junctions into anything outside itself, so a
 * recursive remove cannot reach past it.
 */
export function disposeWorld(world: World): void {
  rmSync(world.root, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 })
}
