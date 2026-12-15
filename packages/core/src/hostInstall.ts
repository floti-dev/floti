/**
 * Installing and updating floti on a host's computer, as far as it can be
 * said without running anything: reading what that computer answered, judging
 * whether this desktop can talk to its floti (P6), choosing which build goes
 * there, and the words the window shows for each outcome.
 *
 * Pure by construction and re-exported through `types.ts`: the desktop's main
 * process runs the lines through the host's own transport
 * (`main/host/remote-install.ts`), and Settings > Hosts draws the offer.
 *
 * Nothing is copied to or run on a computer before the user says yes: the
 * check runs `floti version` there and, only when floti is missing, one line
 * that names its OS and CPU. Both change nothing.
 */

import type { HostSystem, HostTransport } from './hosts'

/** The OSes a floti is built for, as `floti version` and the release's file names say them. */
export type FlotiOs = 'windows' | 'macos' | 'linux'

/** Each OS and CPU a release carries floti for: `packages/desktop/scripts/floti-release.mjs`'s `RELEASE_TARGETS`. */
export const FLOTI_TARGETS: readonly { name: string; os: FlotiOs; cpu: string; platform: string; arch: string }[] = [
  { name: 'windows-x64', os: 'windows', cpu: 'x64', platform: 'win32', arch: 'x64' },
  { name: 'windows-arm64', os: 'windows', cpu: 'arm64', platform: 'win32', arch: 'arm64' },
  { name: 'macos-arm64', os: 'macos', cpu: 'arm64', platform: 'darwin', arch: 'arm64' },
  { name: 'linux-x64', os: 'linux', cpu: 'x64', platform: 'linux', arch: 'x64' },
  { name: 'linux-arm64', os: 'linux', cpu: 'arm64', platform: 'linux', arch: 'arm64' }
]

/**
 * The one line the check runs when floti is missing, to name the computer's OS
 * and CPU: `uname -sm` in a POSIX shell, and in Windows' `cmd` (the shell its
 * OpenSSH runs a line in), where there is no `uname`, the `echo` after `||`.
 */
export const SYSTEM_LINE = 'uname -sm || echo %OS% %PROCESSOR_ARCHITECTURE%'

/** `floti setup`'s status when the host is registered and nobody is signed in (`crates/host/src/setup.rs`). */
export const SETUP_AT_NEXT_SIGN_IN_EXIT = 10

/** `floti connect`'s line when no host is running on that computer (`crates/host/src/connect.rs`). */
export const NO_HOST_LINE = 'floti connect: no Floti host is running there.'

/** A computer's OS and CPU, as the check found them. */
export interface RemoteSystem {
  /** The OS a floti build is named for, or null for one floti is not built for. */
  os: FlotiOs | null
  /** `x64`, `arm64`, or the machine's own word for any other CPU. */
  cpu: string
  /** What the window shows: `Linux · x86_64`, in that computer's own words. */
  label: string
}

/** A floti found on a computer, as its version line says. */
export interface FlotiFound {
  version: string
  /** The protocol it speaks (`1.0`), or null for a floti too old to say. */
  protocol: string | null
}

/**
 * What adding or updating a host found there.
 *
 * - `ready`: a floti this desktop can talk to is there: nothing to install.
 *   `system` is that computer's OS and CPU, as its floti's build names them.
 * - `offer`: floti is missing, or too old to talk to; `id` names the plan
 *   main keeps for `remoteHosts:install`.
 * - `newer`: its floti speaks a protocol newer than this desktop's: update the desktop
 *   on this PC. Nothing is offered there. `ours` is this desktop's protocol and
 *   `desktop` its version.
 * - `noBuild`: there is no floti this desktop can install there.
 * - `failed`: the check could not run there; `lastLine` is what ssh, the
 *   command or that computer's shell wrote, unedited, and `said` all of it.
 *   `cause` is what only main can tell: the transport's program is not on
 *   this PC, or the login printed text before floti's own line, which
 *   `lastLine` then is (`classifyHostFailure`).
 */
export type HostCheck =
  | {
      kind: 'ready'
      found: FlotiFound
      system: RemoteSystem
      /**
       * Where it was found, when the login's PATH does not have it but the
       * install scripts' folder does: the host keeps this path and runs it.
       */
      floti?: string
    }
  | { kind: 'offer'; id: string; offer: InstallOffer }
  | { kind: 'newer'; found: FlotiFound; ours: string; desktop: string }
  | { kind: 'noBuild'; system: RemoteSystem; reason: string }
  | { kind: 'failed'; lastLine: string; said?: string; cause?: 'transportMissing' | 'loginOutput' }

/** What Floti offers to do on a host's computer, said before anything is done. */
export interface InstallOffer {
  system: RemoteSystem
  /** The floti found there, which an update replaces; null when there is none. */
  found: FlotiFound | null
  action: 'install' | 'update'
  /**
   * - `copy`: this desktop's own floti, over the same login, then `floti setup`.
   * - `download`: that computer fetches the release's, then `floti setup`.
   * - `flotiUpdate`: the floti there runs `floti update`, which fetches its
   *   channel's newest floti and relaunches the host through its session
   *   keeper ([`FlotiUpdateVia`] says how it is asked).
   */
  how: 'copy' | 'download' | 'flotiUpdate'
  /** For `flotiUpdate`, how the floti there is asked to run it; absent otherwise. */
  via?: FlotiUpdateVia
  /**
   * For `flotiUpdate`, the floti it installs, as the host's own check found
   * its channel's newest; null when that cannot be told beforehand (over the
   * login). Absent otherwise.
   */
  updatesTo?: string | null
  /** This desktop's version: what `copy` and `download` install, and what an older floti there is behind. */
  version: string
  /** Where it goes there, as that computer's user would write it. */
  folder: string
  /**
   * For an update, how many sessions it ends there, or null when that cannot
   * be told beforehand. A `flotiUpdate` ends none when the new host takes the
   * session keeper back, and every running one when it cannot; it is told
   * only for an update to this desktop's own version, whose keeper link this
   * the desktop knows.
   */
  sessions: number | null
  /**
   * Whether this desktop can talk to the floti found there now: an older floti
   * on a protocol it speaks, as against one too old to talk to.
   */
  talks: boolean
}

/**
 * How `floti update` is asked to run on a host's computer: `connection`, by
 * `update:install` over the host's own connection, which runs
 * `floti update --from-desktop` there and updates the desktop app there too;
 * `login`, by running `floti update --floti-only` over the same login an
 * install uses, which leaves the desktop app there to its own host's offer.
 */
export type FlotiUpdateVia = 'connection' | 'login'

/** The step of an install or update that failed. `update` is a `floti update` run there. */
export type InstallStep = 'stop' | 'install' | 'setup' | 'update'

/** How an install or update ended. */
export type InstallOutcome =
  | {
      ok: true
      /**
       * The full path floti was put at there; absent for a `floti update`,
       * which replaced floti where it was.
       */
      floti?: string
      /** Setup registered the host, nobody is signed in there, and it starts at the next sign-in. */
      startsAtNextSignIn: boolean
    }
  | {
      ok: false
      step: InstallStep
      lastLine: string
      /** Everything the step wrote, when that says more than its last line (a download's 404). */
      said?: string
    }
  /**
   * A `floti update` the desktop did not see replace floti: `lastLine` is the last
   * thing known of it, or null.
   */
  | { ok: null; ended: UnsettledUpdate; lastLine: string | null }

/**
 * How a `floti update` ended without the desktop seeing floti replaced:
 *
 * - `upToDate`: its channel has nothing newer than the floti there; nothing
 *   was replaced and no session ended.
 * - `unconfirmed`: it ended, but the host there is not seen on a newer floti
 *   (it came back on the same one, or ended its update without relaunching).
 * - `stoppedWaiting`: the desktop stopped waiting for it, at the user's word or
 *   after `UPDATE_PATIENCE_MS`; it may still be running there.
 */
export type UnsettledUpdate = 'upToDate' | 'unconfirmed' | 'stoppedWaiting'

/** How long the desktop waits for a `floti update` on a host's computer before it stops waiting. */
export const UPDATE_PATIENCE_MS = 10 * 60 * 1000

/** `floti update --floti-only`'s status when floti is up to date there (`crates/host/src/update`). */
export const UPDATE_UP_TO_DATE_EXIT = 4

/** The title and the fix the window shows for a `floti update` that ended unsettled. */
export function describeUnsettledUpdate(ended: UnsettledUpdate, host: string): { title: string; fix: string } {
  if (ended === 'upToDate') {
    return {
      title: `The Floti host on ${host} is up to date on its channel`,
      fix: `Nothing was replaced and no session ended. To use the host version included with this app instead, install it on ${host}.`
    }
  }
  if (ended === 'stoppedWaiting') {
    return {
      title: `Floti stopped waiting for the update on ${host}`,
      fix: `The update may still be running. Check the version in Settings > Hosts when ${host} reconnects.`
    }
  }
  return {
    title: `Floti couldn’t confirm the update on ${host}`,
    fix: `Check the version in Settings > Hosts. To see all of the update’s output, run floti update in a terminal on ${host}.`
  }
}

/**
 * The first protocol whose floti has `floti update` and whose host serves
 * `update:install`: every floti that speaks it, or a later one, updates
 * itself. A floti on an older protocol is updated by an install.
 */
export const FLOTI_UPDATE_SINCE: ProtocolVersionNumbers = { major: 3, minor: 1 }

/** Whether a floti speaking `protocol` has `floti update`. */
export function hasFlotiUpdate(protocol: ProtocolVersionNumbers): boolean {
  return (
    protocol.major > FLOTI_UPDATE_SINCE.major ||
    (protocol.major === FLOTI_UPDATE_SINCE.major && protocol.minor >= FLOTI_UPDATE_SINCE.minor)
  )
}

/** `1.0` read back into its numbers, or null for anything else. */
export function parseProtocol(text: string): ProtocolVersionNumbers | null {
  const match = /^(\d+)\.(\d+)$/.exec(text.trim())
  return match === null ? null : { major: Number(match[1]), minor: Number(match[2]) }
}

/**
 * The sentence Settings > Hosts says about a connected host on another
 * computer whose floti is older than this desktop's, naming both versions.
 */
export function olderHostSentence(name: string, hostVersion: string, carriedVersion: string): string {
  return `The Floti host on ${name} is version ${hostVersion}. This app includes ${carriedVersion}.`
}

/**
 * The first line of a `floti update` running on host `name`, which starts at
 * the press of Update floti with no question first: the floti it replaces,
 * the version it installs where the host's own check told it (over the
 * connection) or else its channel's newest, and the sessions it ends where it
 * ends some.
 */
export function flotiUpdateWorkingLine(name: string, offer: InstallOffer): string {
  const from = offer.found === null ? '' : ` from ${offer.found.version}`
  const to =
    offer.updatesTo !== undefined && offer.updatesTo !== null
      ? `${offer.updatesTo}, the newest on its channel`
      : 'the newest on its channel'
  const ends =
    offer.sessions !== null && offer.sessions > 0
      ? `, ending ${String(offer.sessions)} session${offer.sessions === 1 ? '' : 's'}, which are offered back when it starts`
      : ''
  return `Updating the Floti host on ${name}${from} to ${to}${ends}…`
}

/**
 * What `remoteHosts:check` is asked about: a host being added, or one added
 * already, by id. A host being added names the `attempt` the add-a-host
 * dialog minted, which `remoteHosts:cancelAdd` stops.
 */
export type HostCheckTarget =
  | { transport: HostTransport; floti?: string; attempt?: string }
  | {
      host: string
      /** Offer an install over the floti there, never `floti update`: after an update found nothing newer. */
      install?: boolean
    }

/** The protocol version as `floti version` and the refused hello say it. */
export interface ProtocolVersionNumbers {
  major: number
  minor: number
}

/** `1.0`. */
export function formatProtocol(version: ProtocolVersionNumbers): string {
  return `${String(version.major)}.${String(version.minor)}`
}

/**
 * The floti `floti version` names (`floti 2.6.0 protocol 1.0 linux x64`), or
 * null for anything else. The OS and CPU are that floti's build.
 */
export function parseVersionLine(output: string):
  | (FlotiFound & {
      protocolNumbers: ProtocolVersionNumbers
      os: string
      cpu: string
    })
  | null {
  for (const line of output.split(/\r?\n/)) {
    const match = /^floti (\S+) protocol (\d+)\.(\d+) (\S+) (\S+)$/.exec(line.trim())
    if (match === null) continue
    const [, version, major, minor, os, cpu] = match as unknown as [string, string, string, string, string, string]
    const protocolNumbers = { major: Number(major), minor: Number(minor) }
    return { version, protocol: formatProtocol(protocolNumbers), protocolNumbers, os, cpu }
  }
  return null
}

/** A version as the host and the desktop name them: `2.4.1`, or a prerelease such as `2.4.1-preview.7`. */
const SEMVER = /^v?(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?$/

/**
 * How two versions order, by semantic versioning's precedence: negative when
 * `a` comes first, positive when `b` does, 0 when they are the same release.
 * A prerelease comes before its release (`2.4.1-preview.7` before `2.4.1`),
 * and its dot-separated parts compare numbers as numbers. Build metadata is
 * ignored. Null when either is not such a version, which says nothing about
 * which is older.
 */
export function compareVersions(a: string, b: string): number | null {
  const left = SEMVER.exec(a.trim())
  const right = SEMVER.exec(b.trim())
  if (left === null || right === null) return null
  for (let index = 1; index <= 3; index++) {
    const difference = Number(left[index]) - Number(right[index])
    if (difference !== 0) return Math.sign(difference)
  }
  const leftPre = left[4]
  const rightPre = right[4]
  if (leftPre === undefined || rightPre === undefined) {
    return leftPre === rightPre ? 0 : leftPre === undefined ? 1 : -1
  }
  const leftParts = leftPre.split('.')
  const rightParts = rightPre.split('.')
  for (let index = 0; index < Math.min(leftParts.length, rightParts.length); index++) {
    const order = comparePrereleasePart(leftParts[index] ?? '', rightParts[index] ?? '')
    if (order !== 0) return order
  }
  return Math.sign(leftParts.length - rightParts.length)
}

function comparePrereleasePart(a: string, b: string): number {
  const numeric = /^\d+$/
  const aNumber = numeric.test(a)
  const bNumber = numeric.test(b)
  if (aNumber && bNumber) return Math.sign(Number(a) - Number(b))
  // A number comes before a word.
  if (aNumber !== bNumber) return aNumber ? -1 : 1
  return a < b ? -1 : a > b ? 1 : 0
}

/**
 * Whether this PC's host runs a floti older than the one this desktop carries:
 * only when both versions read, so a host naming something else is never
 * called older.
 */
export function hostFlotiOlder(hostVersion: string, carriedVersion: string): boolean {
  const order = compareVersions(hostVersion, carriedVersion)
  return order !== null && order < 0
}

/**
 * Which of this PC's host and this desktop is behind the other, as Settings >
 * Hosts and the status bar say it: from the floti version the host's welcome
 * named, or, when it refused this desktop's hello, from the protocol versions it
 * named. `host` and `desktop` name each side the same way: a floti version
 * (`2.4.0`), or `protocol 1.3` when that is all the refusal said.
 *
 * - `older: 'host'`: the host runs an older floti, and is offered Restart
 *   host to update. With `beforeRestart` it speaks protocol 1.x, from before
 *   the restart could be asked for: Restart host to update ends its process
 *   as a crash would, leaving its session keeper running, and the floti the desktop
 *   carries starts and takes every session and terminal over in its tab.
 * - `older: 'desktop'`: this desktop is too old for the host, and is updated.
 */
export type LocalHostVersions =
  | { older: 'host'; host: string; desktop: string; beforeRestart: boolean }
  | { older: 'desktop'; host: string; desktop: string }

/**
 * What a refused hello says of the two sides (`update` is the side it said
 * to update), or, when the host welcomed this desktop, what its floti version
 * says: older only when both versions read and the host's comes first.
 */
export function localHostVersions(
  seen:
    | { refused: { host: ProtocolVersionNumbers; client: ProtocolVersionNumbers; update: 'host' | 'client' } }
    | { hostVersion: string },
  carriedVersion: string
): LocalHostVersions | null {
  if ('refused' in seen) {
    const { host, client, update } = seen.refused
    const named = { host: `protocol ${formatProtocol(host)}`, desktop: `protocol ${formatProtocol(client)}` }
    return update === 'host' ? { older: 'host', ...named, beforeRestart: host.major < 2 } : { older: 'desktop', ...named }
  }
  return hostFlotiOlder(seen.hostVersion, carriedVersion)
    ? { older: 'host', host: seen.hostVersion, desktop: carriedVersion, beforeRestart: false }
    : null
}

/**
 * What Floti does about this PC's host when it is behind (`hostUpdatePlan`):
 * restart it onto the floti a restart starts, whose version is `to`, or
 * restart nothing, saying why in `sentence`.
 */
export type HostUpdatePlan = { kind: 'restart'; to: string } | { kind: 'cannot'; sentence: string }

/**
 * Whether restarting this PC's host onto `target` (the floti a restart
 * starts, at `path`, with what its `floti version` printed, or null when it
 * could not be run) gives this Floti a host it can use. Only a floti whose
 * protocol accepts this Floti's hello (`clientProtocol`, by the host's own
 * rule, `judgeProtocol`) is restarted onto. A refusal that says this Floti is
 * the side to update is never answered with a restart, and a version line
 * that does not read is a floti that cannot be judged, so nothing restarts.
 */
export function hostUpdatePlan(
  refused: { host: ProtocolVersionNumbers; client: ProtocolVersionNumbers; update: 'host' | 'client' } | null,
  target: { path: string; versionLine: string | null },
  clientProtocol: ProtocolVersionNumbers
): HostUpdatePlan {
  const ours = formatProtocol(clientProtocol)
  if (refused?.update === 'client') {
    return {
      kind: 'cannot',
      sentence: `The host on this computer speaks protocol ${formatProtocol(refused.host)}, newer than this Floti desktop (${ours}), so restarting it would not help. Update the Floti desktop app on this computer.`
    }
  }
  const found = target.versionLine === null ? null : parseVersionLine(target.versionLine)
  if (found === null) {
    const why = target.versionLine === null ? 'could not be run to say' : 'did not say'
    return {
      kind: 'cannot',
      sentence: `Floti did not restart the host on this computer: the floti at ${target.path} ${why} which protocol it speaks.`
    }
  }
  const judged = judgeProtocol(found.protocolNumbers, clientProtocol)
  if (judged === 'ok') return { kind: 'restart', to: found.version }
  const named = `Floti did not restart the host on this computer: the floti at ${target.path} is ${found.version} and speaks protocol ${found.protocol}`
  return {
    kind: 'cannot',
    sentence:
      judged === 'tooOld'
        ? `${named}, older than this Floti desktop (${ours}), so a host it starts would refuse it too. Put a floti that speaks protocol ${ours} there.`
        : `${named}, newer than this Floti desktop (${ours}), so a host it starts would refuse this Floti desktop. Update the Floti desktop app on this computer.`
  }
}

/**
 * What is known of a host that welcomed this desktop, gathered step by step
 * as `welcomedHostUpdatePlan` asks for it: where it runs, the floti it runs
 * (its welcome's `hostVersion`), the floti this desktop runs and the keeper
 * link that floti takes back (`keeperLink`, built into this desktop with
 * it); then the plan for the floti a restart starts (`hostUpdatePlan`, with
 * no refusal), and then the link of the keeper the host holds its sessions
 * and plain terminals in, as its `restartAsk` answer names it (null when it
 * runs no keeper).
 */
export interface WelcomedHostFacts {
  /** Whether the host runs on another computer. */
  remote: boolean
  hostVersion: string
  desktopVersion: string
  keeperLink: number
  target?: HostUpdatePlan
  host?: { keeperLink: number | null }
}

/**
 * What Floti does about a host that welcomed it, with the next fact it needs:
 * - `keep`: the host is left running; `why` is the line to log, null when
 *   there is nothing to say (the host is not older, or is on another computer).
 * - `askTarget`: run `floti version` on the floti a restart starts.
 * - `askHost`: ask the host which keeper it runs (`restartAsk`).
 * - `restart`: restart it onto `to`; its keeper carries every session and
 *   plain terminal over, so nothing ends.
 */
export type WelcomedHostUpdate =
  | { kind: 'keep'; why: string | null }
  | { kind: 'askTarget' }
  | { kind: 'askHost'; to: string }
  | { kind: 'restart'; to: string }

/**
 * Whether a host that welcomed this desktop is brought onto the floti this
 * desktop runs. Only this PC's host, only when it runs an older floti than
 * this desktop, only onto a floti a restart starts that is this desktop's own
 * release (whose keeper link is the one this desktop was built with; any other
 * floti's link is not known, so nothing restarts) and can serve it, and only
 * when the host holds everything in a keeper that floti takes back. Then the
 * keeper carries every session and plain terminal over, whatever their
 * number, and nothing ends. A host with no keeper, or a keeper on another
 * link, would end them all, so it is left running, keeping its offer in
 * Settings › Hosts.
 */
export function welcomedHostUpdatePlan(facts: WelcomedHostFacts): WelcomedHostUpdate {
  if (facts.remote || !hostFlotiOlder(facts.hostVersion, facts.desktopVersion)) return { kind: 'keep', why: null }
  const { target, host } = facts
  if (target === undefined) return { kind: 'askTarget' }
  if (target.kind === 'cannot') return { kind: 'keep', why: target.sentence }
  const kept = `Floti did not restart the host on this computer from ${facts.hostVersion} to ${target.to}`
  const offered = 'You can restart the host from Settings › Hosts.'
  if (target.to !== facts.desktopVersion) {
    return {
      kind: 'keep',
      why: `${kept}: that floti is not this Floti’s own ${facts.desktopVersion}, so whether it takes the host’s sessions and terminals over is not known. ${offered}`
    }
  }
  if (host === undefined) return { kind: 'askHost', to: target.to }
  if (host.keeperLink === null) {
    return { kind: 'keep', why: `${kept}: the host runs no session keeper, so its sessions and terminals would end. ${offered}` }
  }
  if (host.keeperLink !== facts.keeperLink) {
    return {
      kind: 'keep',
      why: `${kept}: its session keeper speaks link ${String(host.keeperLink)} and floti ${target.to} takes back link ${String(facts.keeperLink)}, so its sessions and terminals would end. ${offered}`
    }
  }
  return { kind: 'restart', to: target.to }
}

/** `floti 2.4.0`, or `Floti protocol 2.0` for a side named by its protocol. */
function sideName(side: string): string {
  return side.startsWith('protocol ') ? `Floti ${side}` : `floti ${side}`
}

/** The sentence Settings > Hosts and the status bar's hover say about this PC's host's version, naming both sides. */
export function localHostVersionsSentence(versions: LocalHostVersions): string {
  const host = sideName(versions.host)
  const desktop = sideName(versions.desktop)
  if (versions.older === 'desktop') {
    return `The host on this computer runs ${host}, newer than this Floti desktop (${desktop}), so Floti cannot connect to it. Update the Floti desktop app on this computer.`
  }
  if (versions.beforeRestart) {
    return `The host on this computer runs ${host}. This app includes ${desktop}. Restart the host to update it. Your sessions and terminals will stay open.`
  }
  return `The host on this computer runs ${host}. This app includes ${desktop}. Restart the host to review which sessions will end before it updates.`
}

/** What restarting this PC's host on the floti this desktop carries does, asked before anything happens. */
export interface LocalHostRestartOffer {
  /**
   * The floti the host runs now (`2.4.0`), or `protocol 1.4` for a host from
   * before the restart could be asked for, which names only its protocol.
   */
  hostVersion: string
  /**
   * The sessions running in it, whichever device started them; null for a
   * host from before the restart, which cannot be asked.
   */
  sessions: number | null
  /**
   * How many of them the restart ends: none when the carried floti speaks the
   * keeper's link and takes them over, every one when it does not. None for a
   * host from before the restart, whose process is ended as a crash would end
   * it, leaving its keeper for the carried floti to take back.
   */
  ends: number
}

/** The question before restarting this PC's host, naming what it ends. */
export function restartHostQuestion(offer: LocalHostRestartOffer, carriedVersion: string): string {
  if (offer.ends === 0) return `Update the host on this computer to ${carriedVersion}? No session ends.`
  return `Update the host on this computer to ${carriedVersion} and end ${String(offer.ends)} session${offer.ends === 1 ? '' : 's'}?`
}

/** The restart question's confirm button: the danger one only when the restart ends a session. */
export function restartHostConfirmTone(offer: LocalHostRestartOffer): 'danger' | 'primary' {
  return offer.ends > 0 ? 'danger' : 'primary'
}

/** What the restart question says beneath it. */
export function restartHostDetail(offer: LocalHostRestartOffer): string {
  if (offer.sessions === null) {
    return `The host runs Floti ${offer.hostVersion}, from before host restarts could be asked for, so Floti ends its process as a crash would. Sessions and terminals keep running in their tabs and the new host takes them over. Any it can’t take over come back in their own tabs to resume.`
  }
  if (offer.ends === 0) {
    return offer.sessions === 0
      ? 'No session is running in it. Floti starts the new host and connects to it.'
      : 'Every session and terminal keeps running, with its screen, and the new host takes them over.'
  }
  return `Version ${offer.hostVersion} can’t keep these sessions running during the update. After the restart you get one chance to resume them.`
}

/** The version `floti --version` names (`floti 0.1.0`), for a floti too old to have `floti version`. */
export function parseShortVersion(output: string): string | null {
  for (const line of output.split(/\r?\n/)) {
    const match = /^floti (\S+)$/.exec(line.trim())
    if (match !== null) return match[1] ?? null
  }
  return null
}

const OS_LABEL: Record<FlotiOs, string> = { windows: 'Windows', macos: 'macOS', linux: 'Linux' }

function cpuOf(machine: string): string {
  const lower = machine.toLowerCase()
  if (lower === 'x86_64' || lower === 'amd64' || lower === 'x64') return 'x64'
  if (lower === 'aarch64' || lower === 'arm64') return 'arm64'
  return lower
}

/**
 * The OS and CPU `SYSTEM_LINE` answered: `Linux x86_64`, `Darwin arm64`, or
 * Windows' `Windows_NT AMD64`. A Windows login whose shell is MSYS's names
 * itself `MINGW64_NT-10.0 x86_64`. Null for an answer that is none of these.
 */
export function parseSystemLine(output: string): RemoteSystem | null {
  const line = output
    .split(/\r?\n/)
    .map((each) => each.trim())
    .find((each) => each !== '')
  if (line === undefined) return null
  const words = line.split(/\s+/)
  if (words.length !== 2) return null
  const [kernel, machine] = words as [string, string]
  // `%OS%` unexpanded: a shell that is neither.
  if (kernel.includes('%') || machine.includes('%')) return null
  const os: FlotiOs | null =
    kernel === 'Linux'
      ? 'linux'
      : kernel === 'Darwin'
        ? 'macos'
        : kernel === 'Windows_NT' || /^(MINGW|MSYS|CYGWIN)/.test(kernel)
          ? 'windows'
          : null
  const label = `${os === null ? kernel : OS_LABEL[os]} · ${machine}`
  return { os, cpu: cpuOf(machine), label }
}

/** A computer's OS and CPU as a host keeps them (`RemoteHost.system`): the two words of its label. */
export function hostSystem(system: RemoteSystem): HostSystem {
  const [os = system.label, cpu = system.cpu] = system.label.split(' · ')
  return { os, cpu }
}

/** What a floti's own version line says of the computer it runs on. */
export function systemOfBuild(os: string, cpu: string): RemoteSystem {
  const known = os === 'windows' || os === 'macos' || os === 'linux' ? os : null
  return { os: known, cpu, label: `${known === null ? os : OS_LABEL[known]} · ${cpu}` }
}

/**
 * Whether what a shell wrote, with the status it exited with, says the
 * program it was asked to run is not there: `sh`'s and bash's `not found`
 * (status 127), or `cmd`'s `is not recognized`, which it spreads over two
 * lines.
 */
export function saysNotFound(code: number | null, said: string): boolean {
  if (code === 127) return true
  // ssh's own failures: what it says is about ssh, never the line it ran.
  if (code === 255 || code === 0) return false
  return /: (command )?not found\s*$|is not recognized as an internal or external command|: No such file or directory\s*$/m.test(
    said
  )
}

/**
 * Whether this desktop can talk to a floti speaking `remote` (P6): the host
 * accepts its own protocol and the previous minor of the same major. Too old
 * is the host's to update; newer is this desktop's.
 */
export function judgeProtocol(
  remote: ProtocolVersionNumbers,
  ours: ProtocolVersionNumbers
): 'ok' | 'tooOld' | 'newer' {
  const accepted = ours.major === remote.major && (ours.minor === remote.minor || ours.minor + 1 === remote.minor)
  if (accepted) return 'ok'
  const oursIsOlder = ours.major < remote.major || (ours.major === remote.major && ours.minor < remote.minor)
  return oursIsOlder ? 'newer' : 'tooOld'
}

/** Where floti goes on a computer of `os`, in its own user's folder, as that user would write it. */
export function installFolderFor(os: FlotiOs): string {
  return os === 'windows' ? '%LOCALAPPDATA%\\Programs\\Floti\\bin' : '~/.local/bin'
}

/**
 * The line that looks for floti where the install scripts put it, for a
 * login whose PATH does not have that folder (a non-interactive ssh login on
 * macOS reads no startup file that adds `~/.local/bin`): it prints the full
 * path on its own line, then that floti's `floti version` line. Run by
 * `sh`, or by Windows' `cmd`, as every line the check sends is.
 */
export function standaloneProbeLine(os: FlotiOs): string {
  return os === 'windows'
    ? 'echo %LOCALAPPDATA%\\Programs\\Floti\\bin\\floti.exe&& "%LOCALAPPDATA%\\Programs\\Floti\\bin\\floti.exe" version'
    : 'echo "$HOME/.local/bin/floti" && "$HOME/.local/bin/floti" version'
}

/**
 * What `standaloneProbeLine` printed: the path, then the floti `floti
 * version` names. Null unless the path line comes first and a version line
 * right after it, so a login that prints anything of its own is not taken
 * for floti's answer.
 */
export function parseStandaloneProbe(
  output: string
): { path: string; found: NonNullable<ReturnType<typeof parseVersionLine>> } | null {
  const lines = output
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line !== '')
  const [path, version] = lines
  if (path === undefined || version === undefined) return null
  const found = parseVersionLine(version)
  return found === null ? null : { path, found }
}

/** `floti-<version>-<os>-<cpu>`, with `.exe` on Windows: the release's file for that target. */
export function releaseFileName(version: string, os: FlotiOs, cpu: string): string {
  return `floti-${version}-${os}-${cpu}${os === 'windows' ? '.exe' : ''}`
}

/** The entries of a `sha256sum` list: file name to lowercase SHA-256. */
export function parseSums(text: string): Map<string, string> {
  const sums = new Map<string, string>()
  for (const line of text.split(/\r?\n/)) {
    const match = /^([0-9a-fA-F]{64}) [ *](.+)$/.exec(line.trim())
    if (match !== null) sums.set(match[2] as string, (match[1] as string).toLowerCase())
  }
  return sums
}

/** The OS and CPU this desktop runs on, in Node's words, as a floti build names them. */
export function desktopSystem(platform: string, arch: string): { os: FlotiOs | null; cpu: string } {
  const os: FlotiOs | null =
    platform === 'win32' ? 'windows' : platform === 'darwin' ? 'macos' : platform === 'linux' ? 'linux' : null
  return { os, cpu: cpuOf(arch) }
}

/** Which build goes to a computer, and its SHA-256, or why there is none. */
export type InstallSource =
  | { how: 'copy' }
  | { how: 'download'; file: string; sha256: string }
  | { how: 'none'; reason: string }

/**
 * Which floti goes to a computer of `system`: this desktop's own when that
 * computer's OS and CPU are this PC's and this desktop carries one; otherwise the
 * release's build for that target, checked against the SHA-256 this desktop
 * carries for it (`sums`, null for a build that carries none, as a
 * development build does). None when neither fits.
 */
export function chooseSource(options: {
  system: RemoteSystem
  desktop: { platform: string; arch: string }
  ownBuild: boolean
  version: string
  sums: ReadonlyMap<string, string> | null
}): InstallSource {
  const { system } = options
  const here = desktopSystem(options.desktop.platform, options.desktop.arch)
  if (system.os !== null && system.os === here.os && system.cpu === here.cpu && options.ownBuild) {
    return { how: 'copy' }
  }
  const target = FLOTI_TARGETS.find((each) => each.os === system.os && each.cpu === system.cpu)
  if (target === undefined) return { how: 'none', reason: `The Floti host isn’t available for ${system.label} yet.` }
  const file = releaseFileName(options.version, target.os, target.cpu)
  const sha256 = options.sums?.get(file)
  if (sha256 === undefined) {
    return {
      how: 'none',
      reason: `Floti ${options.version} has no published host to send, and the host included with this app isn’t for ${system.label}.`
    }
  }
  return { how: 'download', file, sha256 }
}

/**
 * Whether what an install wrote says its download answered 404: curl's
 * `returned error: 404`, PowerShell's `(404) Not Found` or wget's `ERROR 404`.
 * A 404 is not a network problem: that release has no published floti.
 */
export function saysDownloadNotFound(said: string): boolean {
  return /(?:error:?|ERROR)\s*\(?404\b|\(404\)|\b404 Not Found/i.test(said)
}

/** What a failed step wrote and which floti it was fetching, which say more than the step alone. */
export interface InstallFailureDetail {
  /** Everything the step wrote, when more than its last line is known. */
  said?: string | undefined
  /** The step's last line, read when `said` is absent: a step that wrote one line has no more to say. */
  lastLine?: string | undefined
  /** The floti version the install fetches (this Floti's own). */
  version?: string | undefined
}

/**
 * The title and the fix the window shows for a failed install or update step.
 * An install whose download answered 404 says that version has no published
 * floti and to update Floti on this PC, never to check the network.
 */
export function describeInstallFailure(
  step: InstallStep,
  host: string,
  folder: string,
  detail: InstallFailureDetail = {}
): { title: string; fix: string } {
  if (step === 'install' && detail.version !== undefined && saysDownloadNotFound(detail.said ?? detail.lastLine ?? '')) {
    return {
      title: `The Floti host ${detail.version} has no published build to download`,
      fix: 'Update the Floti desktop app on this computer, then try again.'
    }
  }
  if (step === 'update') {
    return {
      title: `The host update failed on ${host}`,
      fix: `Nothing is replaced until every download has passed its checks, and its sessions keep running. To see all of the update’s output, run floti update in a terminal on ${host}, then try again.`
    }
  }
  if (step === 'stop') {
    return {
      title: `Floti could not stop the host on ${host} for the update`,
      fix: `Nothing was replaced and its sessions are still running. Try again, or run floti update-stop --stop on ${host}.`
    }
  }
  if (step === 'setup') {
    return {
      title: `The Floti host is installed on ${host}, but its setup failed`,
      fix: `To see all of the setup’s output, run floti setup in a terminal on ${host}, then try again.`
    }
  }
  return {
    title: `Installing the Floti host on ${host} failed`,
    fix: `Nothing replaced the host that was there. Check that ${folder} on ${host} can be written to, then try again.`
  }
}
