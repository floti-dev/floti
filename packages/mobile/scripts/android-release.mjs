/**
 * What CI asks before it keeps or publishes a signed APK. Each prints
 * `name=value` lines, as a step's outputs are written, and fails with the reason.
 *
 *   node scripts/android-release.mjs apk <file>
 *     its `version` and the SHA-256 of its `certificate`, never the debug key's
 *   node scripts/android-release.mjs run <run.json> <jobs.json>
 *     the `commit` of a run whose APK may be published, from GitHub's answers
 */
import { execFileSync } from 'node:child_process'
import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { certificateOf, commitOf, versionOf } from './release.mjs'

/** The answer of a program of the newest Android build tools installed. */
function buildTool(name, ...args) {
  const versions = join(process.env.ANDROID_HOME, 'build-tools')
  const newest = readdirSync(versions)
    .filter((version) => /^[\d.]+$/.test(version))
    .sort((a, b) => a.localeCompare(b, 'en', { numeric: true }))
    .at(-1)
  return execFileSync(join(versions, newest, name), args, { encoding: 'utf8' })
}

const readJson = (file) => JSON.parse(readFileSync(file, 'utf8'))

const commands = {
  apk: (file) => ({
    certificate: certificateOf(buildTool('apksigner', 'verify', '--print-certs', file)),
    version: versionOf(buildTool('aapt2', 'dump', 'badging', file))
  }),
  run: (run, jobs) => ({ commit: commitOf(readJson(run), readJson(jobs).jobs, process.env.GITHUB_REPOSITORY) })
}

const [command, ...files] = process.argv.slice(2)
try {
  if (!Object.hasOwn(commands, command ?? '')) throw new Error('Usage: node scripts/android-release.mjs apk <file> | run <run.json> <jobs.json>')
  for (const [name, value] of Object.entries(commands[command](...files))) console.log(`${name}=${value}`)
} catch (error) {
  console.error(`::error::${error.message}`)
  process.exitCode = 1
}
