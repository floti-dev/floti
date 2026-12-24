/**
 * The build number of an app made at `now`: the day, then the hour and minute,
 * in UTC. App Store Connect takes each number once for a version, and only a
 * higher one than the last.
 */
export function buildNumberAt(now) {
  const day = now.toISOString().slice(0, 10).replaceAll('-', '')
  return `${day}.${now.getUTCHours() * 100 + now.getUTCMinutes()}`
}

/** An Apple team's id as somebody typed or saved it, or null where it is none. */
export function teamIdOf(text) {
  const id = text.trim().toUpperCase()
  return /^[A-Z0-9]{10}$/.test(id) ? id : null
}

/** The SHA-256 of the certificate of Expo's debug key, which anybody can sign with. */
const DEBUG_CERTIFICATE = 'fac61745dc0903786fb9ede62a962b399f7348f0bb6f899b8332667591033b9c'

/** The SHA-256 of the one certificate in what `apksigner verify --print-certs` says of an APK, never the debug key's. */
export function certificateOf(report) {
  const found = new Set([...report.matchAll(/certificate SHA-256 digest: ([0-9a-f]{64})\b/g)].map(([, digest]) => digest))
  if (found.size !== 1) throw new Error(`The APK has ${found.size} signing certificates, not one`)
  const [certificate] = found
  if (certificate === DEBUG_CERTIFICATE) throw new Error('The APK is signed with the debug key')
  return certificate
}

/** The version in what `aapt2 dump badging` says of an APK of Floti's. */
export function versionOf(badging) {
  const [, id, version] = /^package: name='([^']*)' versionCode='\d+' versionName='([^']*)'/m.exec(badging) ?? []
  if (id !== 'dev.floti.mobile') throw new Error(`The APK is of ${id ?? 'no app'}, not of dev.floti.mobile`)
  if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error(`The APK's version is "${version}", not three numbers`)
  return version
}

/**
 * The commit of a workflow run whose APK may be published, from GitHub's
 * answers about the run and its jobs. The run itself may have been cancelled or
 * have failed: only its APK job counts.
 */
export function commitOf(run, jobs, repository) {
  const workflow = run.path.split('@')[0]
  if (workflow !== '.github/workflows/mobile.yml') throw new Error(`The run is of ${workflow}, not of the Mobile workflow`)
  if (run.head_repository?.full_name !== repository) throw new Error('The run is of another repository')
  if (run.head_branch !== 'main') throw new Error(`The run is on ${run.head_branch}, not on main`)
  if (!['push', 'workflow_dispatch'].includes(run.event)) throw new Error(`The run came from ${run.event}, not from a push or by hand`)
  const conclusion = jobs.find(({ name }) => name === 'APK (Android)')?.conclusion
  if (conclusion !== 'success') throw new Error(`The run's APK job ended with ${conclusion ?? 'nothing yet'}, not success`)
  return run.head_sha
}
