// What a release is, for .github/workflows/release.yml: which version it may
// be, and exactly which files it carries.
//
//   node release.mjs gate <version> [--dry-run] < tags
//     `tags` is `git ls-remote --tags origin 'refs/tags/v*'`. Prints the
//     decision as JSON: the version, its tag, whether it is a preview, whether
//     the build runs, and why. Refuses (exit 1) a version that is not
//     <major>.<minor>.<patch> with an optional pre-release part, and one that
//     is not tagged yet but is not greater, by semver, than the highest version
//     already tagged. A version already tagged is not built, except in a dry
//     run, which builds everything and publishes nothing.
//
//   node release.mjs preview-version <version> < tags
//     prints the version a dispatched preview is cut as, from the desktop's
//     <version> and the same tag list: `<base>-preview.<N>`, where <base> is
//     <version> without its pre-release part, or the next minor when that is
//     already tagged, and N is one more than the highest preview of <base>
//     tagged. The gate then judges it as it judges any version.
//
//   node release.mjs set-version <version>
//     writes <version> into packages/desktop/package.json, on a runner only:
//     a dispatched preview's version is never committed. floti's build
//     (crates/host/build.rs), electron-builder and every script read it there.
//
//   node release.mjs names <version> [--unsigned] [--platforms <set>]
//     prints every file a release of <version> carries, one per line, sorted:
//     each signed file and its `.minisig` signature beside it. With
//     --unsigned, only the signed files.
//
//   node release.mjs check <folder> <version> [--unsigned] [--platforms <set>]
//     refuses a folder that does not hold exactly those files, or holds two
//     whose names are equal ignoring case (GitHub's asset names ignore it),
//     and prints a Markdown table of each with its size and SHA-256 for the
//     step summary.
//
//   node release.mjs desktop-sums <folder> <version> [--platforms <set>]
//     writes `Floti-<version>-desktop-SHA256SUMS` into <folder>: the SHA-256 of each of
//     the desktop files there, in sha256sum's format, which `floti add
//     desktop` checks a download against. The app carries floti's own list,
//     so that list cannot hold the app; this one is the desktop files'. Its
//     name says `desktop` because floti's is `floti-<version>-SHA256SUMS`,
//     and GitHub's asset names ignore case.
//
// --platforms is `all`, the default and what a stable release always is, or
// `windows`, a Windows preview: the setup and portable exes and the two
// Windows flotis, with the lists, notices and protocol types every release
// carries (PLATFORM_SETS in floti-release.mjs).

import { createHash } from 'node:crypto'
import { createReadStream, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { pipeline } from 'node:stream/promises'
import { fileURLToPath } from 'node:url'
import { formatSums, noticesFileName, releaseFileNames, releaseTargets } from './floti-release.mjs'

// Semver 2.0.0 without build metadata: a `+` part is ignored in precedence, so
// two versions differing only there would be two tags no comparison can order.
const NUMBER = '(0|[1-9]\\d*)'
const IDENTIFIER = '(?:0|[1-9]\\d*|\\d*[A-Za-z-][0-9A-Za-z-]*)'
const VERSION = new RegExp(`^${NUMBER}\\.${NUMBER}\\.${NUMBER}(?:-(${IDENTIFIER}(?:\\.${IDENTIFIER})*))?$`)

/**
 * `{ major, minor, patch, pre }` for a version, with `pre` its pre-release
 * identifiers (empty for a release), or null when it is not one.
 */
export function parseVersion(text) {
  const match = VERSION.exec(text)
  if (match === null) return null
  return {
    major: Number(match[1]),
    minor: Number(match[2]),
    patch: Number(match[3]),
    pre: match[4] === undefined ? [] : match[4].split('.')
  }
}

const isNumeric = (identifier) => /^\d+$/.test(identifier)

/** Semver precedence: negative when `a` is lower, positive when higher, 0 when equal. Both must parse. */
export function compareVersions(a, b) {
  const left = parseVersion(a)
  const right = parseVersion(b)
  if (left === null || right === null) throw new Error(`cannot compare ${a} with ${b}: both must be versions`)
  for (const part of ['major', 'minor', 'patch']) {
    if (left[part] !== right[part]) return left[part] - right[part]
  }
  // A version with a pre-release part is lower than the same version without one.
  if (left.pre.length === 0 || right.pre.length === 0) return right.pre.length - left.pre.length
  for (let i = 0; i < Math.min(left.pre.length, right.pre.length); i++) {
    const x = left.pre[i]
    const y = right.pre[i]
    if (x === y) continue
    if (isNumeric(x) && isNumeric(y)) return Number(x) - Number(y)
    // Numeric identifiers are lower than alphanumeric ones.
    if (isNumeric(x)) return -1
    if (isNumeric(y)) return 1
    return x < y ? -1 : 1
  }
  return left.pre.length - right.pre.length
}

/**
 * The versions `git ls-remote --tags` lists as `v<version>` tags, and the tags
 * it lists that are not versions. Peeled lines (`^{}`) are the same tags again.
 */
export function taggedVersions(lsRemote) {
  const versions = []
  const others = []
  for (const line of lsRemote.split('\n')) {
    const ref = line.trim().split(/\s+/)[1]
    if (ref === undefined || !ref.startsWith('refs/tags/') || ref.endsWith('^{}')) continue
    const tag = ref.slice('refs/tags/'.length)
    if (tag.startsWith('v') && parseVersion(tag.slice(1)) !== null) versions.push(tag.slice(1))
    else others.push(tag)
  }
  return { versions, others }
}

/** The highest of `versions` by semver, or null when there are none. */
export function highestVersion(versions) {
  return versions.reduce((best, each) => (best === null || compareVersions(each, best) > 0 ? each : best), null)
}

/**
 * Whether a push builds `version` and what it would publish. `release` is
 * whether the build runs: false only when the version is already tagged and
 * this is not a dry run. Throws, saying why, for a version the release must
 * refuse.
 */
export function gate({ version, lsRemote, dryRun }) {
  if (parseVersion(version) === null) {
    throw new Error(`version '${version}' is not <major>.<minor>.<patch> with an optional -<pre-release> part`)
  }
  const tag = `v${version}`
  const preview = parseVersion(version).pre.length > 0
  const { versions, others } = taggedVersions(lsRemote)
  const highest = highestVersion(versions)
  const decision = { version, tag, preview, dryRun, highest, ignored: others }

  if (versions.includes(version)) {
    if (!dryRun) return { ...decision, release: false, reason: `${tag} is already tagged; bump the version to cut a new one.` }
    return { ...decision, release: true, reason: `${tag} is already tagged, so a release would not be cut; a dry run builds it anyway.` }
  }
  if (highest !== null && compareVersions(version, highest) <= 0) {
    throw new Error(`version ${version} is not greater than v${highest}, the highest version already tagged; releases only move forward`)
  }
  const after = highest === null ? 'the first tagged version' : `after v${highest}`
  return { ...decision, release: true, reason: `${tag} is not tagged yet, ${after}.` }
}

/**
 * The version a dispatched preview is cut as: `<base>-preview.<N>`. <base> is
 * `version` without its pre-release part, or the next minor when <base> is
 * already tagged, since a preview of a released version would sort below it.
 * N is one more than the highest `v<base>-preview.<N>` tagged, or 1.
 */
export function previewVersion({ version, lsRemote }) {
  const parsed = parseVersion(version)
  if (parsed === null) {
    throw new Error(`version '${version}' is not <major>.<minor>.<patch> with an optional -<pre-release> part`)
  }
  const { versions } = taggedVersions(lsRemote)
  let base = `${parsed.major}.${parsed.minor}.${parsed.patch}`
  if (versions.includes(base)) base = `${parsed.major}.${parsed.minor + 1}.0`
  let highest = 0
  for (const each of versions) {
    const { major, minor, patch, pre } = parseVersion(each)
    if (`${major}.${minor}.${patch}` !== base || pre.length !== 2 || pre[0] !== 'preview' || !isNumeric(pre[1])) continue
    highest = Math.max(highest, Number(pre[1]))
  }
  return `${base}-preview.${highest + 1}`
}

/**
 * The text of a package.json with its top-level version set to `version`,
 * the rest left as it was. Refuses a text whose version it cannot find.
 */
export function withVersion(packageJson, version) {
  if (parseVersion(version) === null) throw new Error(`version '${version}' is not a version`)
  const changed = packageJson.replace(/^(\s*"version"\s*:\s*)"[^"]*"/m, (_, key) => `${key}"${version}"`)
  if (JSON.parse(changed).version !== version) throw new Error('the package.json names no version to replace')
  return changed
}

/** The desktop files a release of `version` built for `platforms` carries. */
export function desktopFileNames(version, platforms = 'all') {
  const windows = [`Floti-${version}-portable.exe`, `Floti-${version}-setup.exe`]
  const others = [`Floti-${version}-arm64.dmg`, `Floti-${version}-arm64-mac.zip`, `Floti-${version}-linux-x64.AppImage`]
  return releaseTargets(platforms).some((target) => target.os !== 'windows') ? [...windows, ...others] : windows
}

/**
 * `Floti-<version>-desktop-SHA256SUMS`: the SHA-256 of each desktop file,
 * signed like every file. Not `Floti-<version>-SHA256SUMS`: floti's list is
 * `floti-<version>-SHA256SUMS`, and GitHub's asset names ignore case.
 */
export function desktopSumsName(version) {
  return `Floti-${version}-desktop-SHA256SUMS`
}

/**
 * Writes `Floti-<version>-desktop-SHA256SUMS` into `folder`, listing each
 * desktop file of `platforms` there, sorted, and returns its path. A desktop
 * file missing from `folder` is an error.
 */
export async function writeDesktopSums(folder, version, platforms = 'all') {
  const entries = []
  for (const name of [...desktopFileNames(version, platforms)].sort()) {
    entries.push({ name, sha256: await sha256Of(join(folder, name)) })
  }
  const file = join(folder, desktopSumsName(version))
  writeFileSync(file, formatSums(entries))
  return file
}

/** The generated protocol types, as one archive. */
export function protocolFileName(version) {
  return `floti-protocol-${version}.tar.gz`
}

/** A file's minisign signature, beside it. */
export function signatureName(name) {
  return `${name}.minisig`
}

/**
 * The files of a release of `version` built for `platforms` that are signed,
 * sorted as jq and `LC_ALL=C sort` sort them: the desktop files and their
 * SHA-256 list, the protocol types, the floti files and their SHA-256 list,
 * and floti's third-party notices.
 */
export function signedFileNames(version, platforms = 'all') {
  return [
    ...desktopFileNames(version, platforms),
    desktopSumsName(version),
    protocolFileName(version),
    ...releaseFileNames(version, platforms),
    noticesFileName(version)
  ].sort()
}

/**
 * Every file a release of `version` carries, sorted as jq and `LC_ALL=C sort`
 * sort them: each signed file and its signature. With `signed: false`, the
 * signed files alone, as they are before signing.
 */
export function releaseAssetNames(version, { signed = true, platforms = 'all' } = {}) {
  const names = signedFileNames(version, platforms)
  return signed ? names.flatMap((name) => [name, signatureName(name)]).sort() : names
}

/**
 * The names among `names` that equal another when case is ignored, each group
 * sorted and joined with " and ", the groups sorted. GitHub's release asset
 * names ignore case, so it refuses the second of such a pair as a name that
 * already exists, after the release's draft is made and its other files are
 * up.
 */
export function caseCollisions(names) {
  const byFolded = new Map()
  for (const name of new Set(names)) {
    const folded = name.toLowerCase()
    byFolded.set(folded, [...(byFolded.get(folded) ?? []), name])
  }
  return [...byFolded.values()]
    .filter((group) => group.length > 1)
    .map((group) => group.sort().join(' and '))
    .sort()
}

/**
 * Why a folder's file names are not exactly a release's files, or null when
 * they are. Two names equal ignoring case are a problem too, whether the
 * release expects them or not: GitHub would refuse the second.
 */
export function assetsProblem(names, version, { signed = true, platforms = 'all' } = {}) {
  const expected = releaseAssetNames(version, { signed, platforms })
  const have = new Set(names)
  const missing = expected.filter((name) => !have.has(name))
  const extra = [...have].filter((name) => !expected.includes(name)).sort()
  const collisions = caseCollisions([...names, ...expected])
  const problems = []
  if (missing.length > 0) problems.push(`missing ${missing.join(', ')}`)
  if (extra.length > 0) problems.push(`not a release file: ${extra.join(', ')}`)
  if (collisions.length > 0) problems.push(`equal ignoring case, which GitHub refuses as one name: ${collisions.join('; ')}`)
  return problems.length > 0 ? problems.join('; ') : null
}

/** A Markdown table of each file with its size and SHA-256. */
export function summaryTable(rows) {
  const lines = ['| File | Size | SHA-256 |', '|---|---:|---|']
  for (const { name, size, sha256 } of rows) lines.push(`| \`${name}\` | ${String(size)} | \`${sha256}\` |`)
  return `${lines.join('\n')}\n`
}

async function sha256Of(file) {
  const hash = createHash('sha256')
  await pipeline(createReadStream(file), hash)
  return hash.digest('hex')
}

async function check(folder, version, { signed, platforms }) {
  const names = readdirSync(folder)
  const problem = assetsProblem(names, version, { signed, platforms })
  if (problem !== null) {
    throw new Error(`${folder} is not the files a release of ${version} for ${platforms} carries${signed ? '' : ' before signing'}: ${problem}`)
  }
  const rows = []
  for (const name of releaseAssetNames(version, { signed, platforms })) {
    const file = join(folder, name)
    rows.push({ name, size: statSync(file).size, sha256: await sha256Of(file) })
  }
  return summaryTable(rows)
}

/**
 * A command's words and the flags it was given: `--unsigned` and `--dry-run`
 * on their own, `--platforms` with the set after it (`all` when absent).
 */
function readArgs(given) {
  const words = []
  const flags = { unsigned: false, dryRun: false, platforms: 'all' }
  for (let i = 0; i < given.length; i++) {
    const word = given[i]
    if (word === '--unsigned') flags.unsigned = true
    else if (word === '--dry-run') flags.dryRun = true
    else if (word === '--platforms' && i + 1 < given.length) flags.platforms = given[++i]
    else words.push(word)
  }
  // An unknown set is refused before anything is read or written.
  releaseTargets(flags.platforms)
  return { words, ...flags }
}

const PACKAGE_JSON = resolve(import.meta.dirname, '..', 'package.json')

async function main(args) {
  const [command, ...given] = args
  const { words, unsigned, dryRun, platforms } = readArgs(given)
  const signed = !unsigned
  const only = (allowed) => (!unsigned || allowed.unsigned) && (!dryRun || allowed.dryRun) && (platforms === 'all' || allowed.platforms)
  if (command === 'gate' && words.length === 1 && only({ dryRun: true })) {
    console.log(JSON.stringify(gate({ version: words[0], lsRemote: readFileSync(0, 'utf8'), dryRun })))
  } else if (command === 'preview-version' && words.length === 1 && only({})) {
    console.log(previewVersion({ version: words[0], lsRemote: readFileSync(0, 'utf8') }))
  } else if (command === 'set-version' && words.length === 1 && only({})) {
    writeFileSync(PACKAGE_JSON, withVersion(readFileSync(PACKAGE_JSON, 'utf8'), words[0]))
    console.log(`packages/desktop/package.json now names ${words[0]}`)
  } else if (command === 'names' && words.length === 1 && only({ unsigned: true, platforms: true })) {
    for (const name of releaseAssetNames(words[0], { signed, platforms })) console.log(name)
  } else if (command === 'check' && words.length === 2 && only({ unsigned: true, platforms: true })) {
    process.stdout.write(await check(words[0], words[1], { signed, platforms }))
  } else if (command === 'desktop-sums' && words.length === 2 && only({ platforms: true })) {
    console.log(await writeDesktopSums(words[0], words[1], platforms))
  } else {
    console.error(
      'usage: node release.mjs gate <version> [--dry-run] < tags | preview-version <version> < tags | set-version <version> | names <version> [--unsigned] [--platforms <set>] | check <folder> <version> [--unsigned] [--platforms <set>] | desktop-sums <folder> <version> [--platforms <set>]'
    )
    return 2
  }
  return 0
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    process.exitCode = await main(process.argv.slice(2))
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error))
    process.exitCode = 1
  }
}
