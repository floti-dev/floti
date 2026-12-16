// `pnpm dev`, against a data directory of its own.
//
// Why this exists at all: an unpackaged Electron run with no directory of its
// own uses **the installed app's own directory** (`paths.ts`:
// `%LOCALAPPDATA%\Floti\desktop`, `~/Library/Application Support/Floti/desktop`,
// `~/.local/share/floti/desktop`). Before this script, `pnpm dev` shared
// `desktop.db`, `overlays/` and the Chromium profile with whichever copy of the
// app the developer had open, and two processes fought over one Chromium
// profile ("Unable to move the cache: Access is denied").
//
// Every check already gets a directory of its own through `isolate.mjs`. This is
// the same mechanism, pointed at `dev` under the isolated base (`%LOCALAPPDATA%\Floti Dev`
// on Windows, `~/Library/Application Support/Floti Dev` on macOS,
// `${XDG_DATA_HOME:-~/.local/share}/floti-dev` on Linux; see `isolatedBaseFor`), with `concurrent`
// on - because unlike a check, this is a window somebody leaves open, and a
// second `pnpm dev` is a second window rather than a mistake.
//
//   pnpm dev            isolated, seeded from a copy of the real database
//   pnpm dev --fresh    isolated, no database at all: the first-run state
//   pnpm dev --drive    isolated, with a debugging port and only the fake agents
//   pnpm dev:live       today's behaviour, against the installed app's directory
//
// The database and the **templates** directory are seeded on opposite rules,
// and `seedTemplates` below says why: one is a mirror nobody authors into, and
// since M14 the other is a place a person writes. `--fresh` resets both.
//
// What plain `pnpm dev` deliberately does **not** isolate is `~/.claude`.
// `CLAUDE_CONFIG_DIR` moves credentials too, so a dev app pointed at a fixture
// home cannot sign in and cannot host a real session - and a dev mode that
// cannot launch a session is not one anybody would use to look at the app. The
// residue is real and named: dev sessions land in the real
// `~/.claude/history.jsonl`.
//
// `pnpm dev --drive` is the other way round: it starts only the fake agents
// (`drive-agents.ts`), each chosen in the dev database on every launch, with
// Claude Code's config folder beside them, so a window an agent drives never
// runs a real agent or writes the real `~/.claude`. A plain `pnpm dev` after
// it takes those fakes back out of its dev host's settings, which outlast
// the window and are the same for both kinds of run in every checkout.

import { spawnSync } from 'node:child_process'
import { cpSync, existsSync, lstatSync, readdirSync, readFileSync, rmSync, statSync } from 'node:fs'
import { createRequire } from 'node:module'
import { homedir } from 'node:os'
import { join, relative, resolve } from 'node:path'
import { ensureDevHostForReal } from './dev-host.mjs'
import { isolate, isolatedBaseFor, isolatedRoot, realDataDir } from './isolate.mjs'

// The window connects to the floti in the cargo target folder, which nothing
// else builds: build it when it is missing or older than this client, before
// anything is set up, and open no window when that fails.
try {
  ensureDevHostForReal()
} catch (error) {
  console.error(`\n${error instanceof Error ? error.message : String(error)}`)
  process.exit(1)
}

const desktopDir = resolve(import.meta.dirname, '..')
const require = createRequire(import.meta.url)

const argv = process.argv.slice(2)
const fresh = argv.includes('--fresh')
const driveArg = argv.find((arg) => arg === '--drive' || arg.startsWith('--drive='))
const passthrough = argv.filter((arg) => arg !== '--fresh' && arg !== driveArg)

const { root, dataDir, env } = isolate('dev', { seed: !fresh, concurrent: true, group: null })
const templates = seedTemplates(dataDir, fresh)

/**
 * Chromium's remote debugging port, for `scripts/drive-dev.mjs`.
 *
 * **Off unless asked for.** An open debugging port is a door into a process
 * that can start sessions, and this repository's habit with doors is not to
 * build the ones nothing needs - the artifact scheme is `corsEnabled: false`
 * for the same reason. One flag is a small price for the port not existing the
 * rest of the time, and the window it opens runs only the fake agents.
 *
 * `electron-vite` reads it from the environment and passes
 * `--remote-debugging-port` to the app it starts, including across a `--watch`
 * restart.
 */
const drivePort = driveArg === undefined ? null : (driveArg.split('=')[1] ?? '9333')
if (drivePort !== null) env.REMOTE_DEBUGGING_PORT = drivePort

/**
 * A driven window's agents: the fakes, chosen in the dev database after its
 * copy above and before the app opens it. `drive-agents.ts` is TypeScript
 * that writes through `@floti/core`'s own store, so it is loaded through
 * Vite's module runner, the way Vite loads a config file.
 *
 * A plain window's agents are the real ones, so it takes out of its dev
 * host's settings the fakes any earlier `--drive` run in this folder chose,
 * from whichever checkout it ran: they outlast that run, and the carry never
 * removes one (`forgetDriveAgents`). A dev host still running from an
 * earlier window is told through its own settings write, since it keeps the
 * program each agent launches in memory; with none running, its database is
 * written. Opening a window whose sessions would run a fake, or a program
 * that no longer exists, is what this prevents, so a failure here opens
 * nothing.
 */
const driveAgents = await loadDriveAgents()
const drive = drivePort === null ? null : driveAgents.prepareDriveAgents(root, dataDir, { fresh })
if (drive !== null) Object.assign(env, drive.env)
let forgotten = { dropped: [], through: 'database' }
if (drive === null) {
  try {
    const repoRoot = resolve(desktopDir, '..', '..')
    const appVersion = JSON.parse(readFileSync(join(desktopDir, 'package.json'), 'utf8')).version
    forgotten = await driveAgents.forgetDriveAgents(dataDir, isolatedBase(), {
      reach: driveAgents.reachDevHost({ dataDir, repoRoot, appVersion, env })
    })
  } catch (error) {
    console.error(
      `\ncould not take the fake agents of an earlier --drive run out of the dev host's settings (${driveAgents.devHostDatabase(dataDir)}): ` +
        `${error instanceof Error ? error.message : String(error)}\n` +
        'a plain dev window would otherwise run them in place of the real agents - stopping'
    )
    process.exit(1)
  }
}

console.log('')
console.log(`Floti dev is isolated: ${dataDir}`)
console.log(`  database   ${fresh ? 'none - this is the first-run state' : 'a copy of the real one, taken just now'}`)
console.log(`  templates  ${templates}`)
if (drive === null) {
  console.log(`  ~/.claude  the real one, so sessions are real sessions`)
  if (forgotten.dropped.length > 0) {
    const where = forgotten.through === 'host' ? 'through the running dev host' : "in the dev host's database"
    console.log(
      `  agents     the real ones; took out the fakes an earlier --drive run chose for ${forgotten.dropped.join(', ')}, ${where}`
    )
  }
} else {
  for (const agent of drive.agents) console.log(`  agents     ${agent.backend}: ${agent.program} (a fake; only fakes run)`)
  console.log(`  ~/.claude  ${drive.claudeConfigDir} (the fake's own)`)
  console.log(`  drive      127.0.0.1:${drivePort} - node scripts/drive-dev.mjs text`)
}
console.log('')

// What the real directory looked like on the way in, so the claim this whole
// script exists to make - that a dev run does not touch it - is checked rather
// than asserted. A listing and one mtime: reading the code cannot tell you
// whether some path still resolves `userData` the old way.
const before = snapshot(realDataDir())
const templatesBefore = templatesSnapshot()

/**
 * `electron-vite dev --watch`, run through Node rather than the `.bin` shim.
 *
 * The shim is a `.CMD` on Windows and spawning one needs `shell: true`, which
 * hands the argument array to a shell as unescaped concatenation - and one of
 * these arguments is a path. `dist-win.mjs` avoids the same trap for pnpm.
 *
 * The bin is reached through the package's own `package.json` rather than
 * `require.resolve('electron-vite/bin/…')`: the package declares `exports` and
 * does not list its bin there, so the subpath resolve fails outright. The
 * `bin` field is the authority for where it is, and `package.json` is exported.
 *
 * `--watch` is what makes the main process and preload reload; without it only
 * the renderer has HMR. `--` forwards the rest to the Electron app itself.
 */
const manifestPath = require.resolve('electron-vite/package.json')
const manifest = JSON.parse(readFileSync(manifestPath, 'utf8'))
const cli = resolve(manifestPath, '..', manifest.bin['electron-vite'])
const { status } = spawnSync(
  process.execPath,
  [cli, 'dev', '--watch', '--', ...passthrough],
  { cwd: desktopDir, stdio: 'inherit', env }
)

report(before, snapshot(realDataDir()))
reportTemplates(templatesBefore, templatesSnapshot())
process.exit(status ?? 1)

async function loadDriveAgents() {
  const { runnerImport } = await import('vite')
  const { module } = await runnerImport(join(import.meta.dirname, 'drive-agents.ts'), {
    configFile: false,
    root: desktopDir,
    logLevel: 'error'
  })
  return module
}

function isolatedBase() {
  return isolatedBaseFor(process.platform, process.env, homedir())
}

/**
 * The real templates directory, and where dev's copy of it goes.
 *
 * `templates` in the user's config folder is the installed app's, resolved here
 * the same way `paths.ts` resolves it for the run that is not portable:
 * `~/.config/floti`. Dev gets a **copy**
 * rather than a share, because the dev app can now write templates and a shared
 * directory would be somebody's real one.
 *
 * **The copy is taken once, when dev's own directory is absent, and never
 * again** - which is the opposite of what the database does, deliberately. The
 * database is a mirror: nobody authors into dev's copy of it expecting to keep
 * it, so a fresh `VACUUM INTO` every launch is right. A template is a thing a
 * person *writes*, and M14 made the dev app able to write one - so wiping and
 * re-copying at every launch would mean a template authored in `pnpm dev` is
 * gone the next time the window opens. That is a data-loss bug, and it is not
 * one a developer would suspect, because everything else about a dev run is
 * disposable.
 *
 * This is the same rule the local host's template seeding
 * (`crates/host/src/workspace/templates/seed.rs`) applies to the real directory, for the same reason: **nothing here
 * keeps hashes, so nothing here can tell a template you authored from a stale
 * copy of a real one.** When the two cases are indistinguishable, the one that
 * must never happen decides, and that one is destroying authored work.
 *
 * The accepted cost is stated rather than worked around: dev's templates
 * *diverge* from the real ones once the first copy is taken. It is not silent -
 * the launch banner says which of the three happened and how old the copy is -
 * and there are two one-step remedies, both of which already existed:
 * `pnpm dev --fresh` re-copies, and deleting the directory is the same "reset"
 * the shipped README documents for the real one.
 *
 * Reparse points are skipped rather than followed: `cpSync` walking a junction
 * would copy whatever it points at, and the engine refuses one inside a
 * template anyway.
 */
function seedTemplates(dataDir, fresh) {
  const source = realTemplatesDir()
  const dest = join(dataDir, 'templates')

  if (fresh) rmSync(dest, { recursive: true, force: true })

  if (existsSync(dest)) {
    const mine = countTemplates(dest)
    return (
      `${dest} (${mine === 1 ? '1 template' : `${String(mine)} templates`}, dev's own - ` +
      "kept, because anything authored here would otherwise be lost at the next launch. " +
      '`pnpm dev --fresh` re-copies from the real one.)'
    )
  }
  if (!existsSync(source)) {
    return `${dest} (nothing at ${source} to copy; the app seeds its own)`
  }
  cpSync(source, dest, {
    recursive: true,
    filter: (from) => !lstatSync(from).isSymbolicLink()
  })
  return `${dest} (a copy of ${source}, taken just now)`
}

/** Directories under the templates directory - a template is a folder. */
function countTemplates(dir) {
  try {
    return readdirSync(dir, { withFileTypes: true }).filter((entry) => entry.isDirectory()).length
  } catch {
    return 0
  }
}

function realTemplatesDir() {
  return join(homedir(), '.config', 'floti', 'templates')
}

/** Every file under the real templates directory, with size and mtime. */
function templatesSnapshot(dir = realTemplatesDir(), base = dir, into = []) {
  let entries
  try {
    entries = readdirSync(dir, { withFileTypes: true })
  } catch {
    return into.sort()
  }
  for (const entry of entries) {
    const path = join(dir, entry.name)
    if (entry.isDirectory()) {
      templatesSnapshot(path, base, into)
      continue
    }
    try {
      const stat = statSync(path)
      into.push(`${relative(base, path)} ${String(stat.size)}@${String(Math.floor(stat.mtimeMs))}`)
    } catch {
      into.push(`${relative(base, path)} ?`)
    }
  }
  return into.sort()
}

/**
 * Says whether the real templates directory moved while dev was up.
 *
 * The same shape as `report` above and for a stronger reason: "the dev app
 * never writes to the user's config folder" is a criterion, and the installed app
 * writes there only once ever - at its own first start - so unlike the
 * database, a change here is almost certainly this run's. Printed rather than
 * thrown all the same; the installed app is allowed to be running.
 */
function reportTemplates(start, end) {
  if (start.join('\n') === end.join('\n')) {
    console.log(
      `${realTemplatesDir()} is unchanged: ${String(end.length)} file(s) (size@mtime compared).`
    )
    return
  }
  console.log(`\n${realTemplatesDir()} CHANGED while dev was up:`)
  for (const line of end.filter((entry) => !start.includes(entry))) console.log(`  now      ${line}`)
  for (const line of start.filter((entry) => !end.includes(entry))) console.log(`  was      ${line}`)
  console.log(`  Dev is supposed to write only to its own copy under ${isolatedRoot('dev', null)}.`)
}

/** Entry names and the database's size and mtime, which is what a run moves. */
function snapshot(dir) {
  if (!existsSync(dir)) return { entries: [], db: null }
  const db = join(dir, 'desktop.db')
  let stamp = null
  try {
    const stat = statSync(db)
    stamp = `${String(stat.size)}@${String(Math.floor(stat.mtimeMs))}`
  } catch {
    // No database there, which the comparison below reports as such.
  }
  return { entries: readdirSync(dir).sort(), db: stamp }
}

/**
 * Says whether the real directory moved while dev was up.
 *
 * Printed rather than thrown, and this is the honest form: acceptance asks for
 * dev to write nothing there, but the installed Floti is allowed to be running
 * at the same time - that is the other half of what this change is for - and a
 * running desktop writes to its own directory constantly. So the comparison names
 * what changed and leaves the reading to whoever is looking, rather than
 * failing a dev run over somebody else's write.
 */
function report(start, end) {
  const added = end.entries.filter((entry) => !start.entries.includes(entry))
  const removed = start.entries.filter((entry) => !end.entries.includes(entry))
  const dbMoved = start.db !== end.db

  if (added.length === 0 && removed.length === 0 && !dbMoved) {
    // The numbers, not just the verdict: "unchanged" printed with nothing
    // behind it is what a comparison against an empty listing would also say.
    console.log(
      `\n${realDataDir()} is unchanged: ${String(end.entries.length)} entries, ` +
        `desktop.db ${end.db ?? 'absent'} (size@mtime).`
    )
    return
  }

  console.log(`\n${realDataDir()} CHANGED while dev was up:`)
  if (added.length > 0) console.log(`  added    ${added.join(', ')}`)
  if (removed.length > 0) console.log(`  removed  ${removed.join(', ')}`)
  if (dbMoved) console.log(`  desktop.db  ${String(start.db)} -> ${String(end.db)}`)
  console.log('  If the installed app was open, this is its own writing. If it was')
  console.log('  not, something in the dev run is still resolving the real userData.')
}
