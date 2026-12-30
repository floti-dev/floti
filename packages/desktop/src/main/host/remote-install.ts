import type { ChildProcess } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import {
  compareVersions,
  flotiLine,
  flotiStatus,
  flotiPathProblem,
  FLOTI_TARGETS,
  formatProtocol,
  hasFlotiUpdate,
  hostFlotiOlder,
  installCommand,
  INSTALL_SITE,
  isPreview,
  judgeProtocol,
  NO_HOST_EXIT,
  parseShortVersion,
  parseSystemLine,
  parseVersionLine,
  parseStandaloneProbe,
  saysNotFound,
  standaloneProbeLine,
  SETUP_AT_NEXT_SIGN_IN_EXIT,
  SYSTEM_FALLBACK_LINE,
  SYSTEM_LINE,
  UPDATE_PATIENCE_MS,
  UPDATE_PREVIEW_SINCE,
  UPDATE_UP_TO_DATE_EXIT,
  USAGE_EXIT,
  systemOfBuild,
  type FlotiFound,
  type FlotiOs,
  type HostCheck,
  type HostTransport,
  type InstallOutcome,
  type ProtocolVersionNumbers,
  type RemoteSystem
} from '@floti/core/types'
import { HostConnectionEnded, type HostConnection, type HostSubscription } from './client'
import type * as P from './protocol'
import { runsAsWritten, systemWsl, transportArgv, type TransportPrograms } from './remote-launcher'

/**
 * Installing and updating floti on a host's computer, over the same login
 * this device reaches the host by: `ssh -o BatchMode=yes <target> <line>`, or
 * the user's command with the line last, run without a shell on this PC.
 * Nothing is sent but the line: a computer downloads floti for itself.
 *
 * - The check changes nothing on either computer. It runs `floti version`
 *   there (the floti path the host keeps, when it keeps one) and, only when
 *   that says floti is not there, `SYSTEM_LINE` for its OS and CPU
 *   (`SYSTEM_FALLBACK_LINE` for a PowerShell login), then
 *   `standaloneProbeLine`, which finds a floti where the install scripts
 *   put it on a login whose PATH lacks that folder (a non-interactive ssh
 *   login on macOS) and keeps it by its full path; for a
 *   floti too old to talk to, also `floti update-stop --ask`, which counts the
 *   sessions an update would end. Compatibility is judged from the protocol
 *   `floti version` names, as the host judges a hello (P6).
 * - What it found is kept here under an id, with the plan of what to do; the
 *   window gets the offer and answers with that id, or cancels it. The
 *   window never says what to run.
 * - A computer with no floti, or one too old for `floti update`, is offered
 *   floti.dev's install command (`installCommand`). Nothing runs there before
 *   `install`. Then an update first stops the old host for the update
 *   (`floti update-stop --stop`, which keeps its sessions' rows to offer
 *   back), the command runs, its output told as it goes, and floti is looked
 *   for there again. The scripts install stable releases alone, so a preview
 *   desktop follows with `floti update --preview <its version>`. A desktop
 *   that was never released offers nothing.
 * - Every failure is the last line written there, unedited, with the step it
 *   failed at.
 *
 * An added host's Update floti (`checkUpdate`) offers the same, and more:
 * a host whose floti is older than this desktop's gets the offer even while
 * this desktop can talk to it. Where the floti there has `floti update`
 * (`hasFlotiUpdate`), the update is that, which relaunches the host through
 * its session keeper, so it stops nothing first:
 *
 * - A preview desktop runs `floti update --preview <its version>` over the
 *   login, which leaves the channel that computer follows as it is.
 * - A host this desktop is connected to is told to look for a new version
 *   now (`update:check`), which also puts a newer floti in place and
 *   relaunches the host. Then it is asked to run `update:install`, which
 *   runs `floti update --from-desktop` and, on a computer that also has the
 *   desktop app, closes that app (keeping its sessions), replaces it and
 *   opens it again. Its steps are heard on `update:state`. It went well only
 *   once the host's link connects again on a newer floti
 *   (`hostVersionAfter`).
 * - Any other host, and a connected one that does not keep floti up to date,
 *   runs `floti update --floti-only` over the login, which replaces floti
 *   alone, never waits for an app, and exits `UPDATE_UP_TO_DATE_EXIT` when
 *   its channel has nothing newer.
 *
 * No wait on either way is without end: the user’s Stop waiting (`cancel`) ends
 * it, or `UPDATE_PATIENCE_MS`. Either says it stopped waiting, and it may
 * still be running there.
 *
 * A `floti update` offer starts at once: Settings > Computers & phones runs it
 * as the check answers, with no question. Only an install, which stops the
 * host there and ends its sessions, says first what it does and waits for a
 * yes.
 */

/** How one run of the transport ended, with what it wrote. */
export interface TransportRun {
  code: number | null
  stdout: string
  stderr: string
  /** Why the transport's program could not be run on this PC at all. */
  error?: string
  /** The transport's program is not on this PC (`ENOENT`): no ssh, or no such command. */
  notFound?: boolean
}

/** How a run's last argument goes on its command line. */
export interface RunHow {
  /**
   * The last argument is appended to the command line as written, never
   * quoted as one argument, and the program runs with `WSL_UTF8=1`: for this
   * PC's `wsl.exe` (`runsAsWritten`).
   */
  asWritten?: boolean
  /** Told the last whole line the program has written on its standard output, each time it changes. */
  progress?: (line: string) => void
}

/**
 * Runs `argv` without a shell, with nothing on its standard input. When
 * `signal` aborts, the run is stopped: its program ends.
 */
export type RunTransport = (
  argv: readonly string[],
  signal?: AbortSignal,
  how?: RunHow
) => Promise<TransportRun>

export interface RemoteInstallDeps {
  run: RunTransport
  /** The programs that run this PC's ssh and `wsl.exe`: `ssh` and System32's when absent. */
  programs?: TransportPrograms
  /** This process's environment, where System32 is found when `wsl` is absent. */
  env?: NodeJS.ProcessEnv
  /** This desktop's version, which is floti's. */
  version: string
  /** The protocol this desktop speaks. */
  protocol: ProtocolVersionNumbers
  /** Whether this desktop is a release's, so there is a floti to install for it. */
  released: () => boolean
  /** Where the install command downloads from: `INSTALL_SITE` unless a test says. */
  site?: string
  newId?: () => string
  /**
   * The floti version host `id`'s link next connects with, or null once
   * `signal` aborts first (`RemoteHostLinks.reconnected`).
   */
  hostVersionAfter: (id: string, signal: AbortSignal) => Promise<string | null>
  /** How long an install or a `floti update` is waited on: `UPDATE_PATIENCE_MS` unless a test says. */
  patienceMs?: number
  /**
   * How long an update that ended its run with the host still connected is
   * given for that connection to end, as the host's relaunch ends it:
   * `RELAUNCH_GRACE_MS` unless a test says.
   */
  graceMs?: number
  setTimeout?: (run: () => void, ms: number) => unknown
  clearTimeout?: (timer: unknown) => void
  log: (line: string) => void
}

/** How long an update that ended its run is given for its host's relaunch to end the connection. */
export const RELAUNCH_GRACE_MS = 15_000

/** An added host, as Update floti checks it. */
export interface UpdateTarget {
  id: string
  transport: HostTransport
  floti?: string | undefined
}

export interface RemoteInstaller {
  /**
   * What is on that computer, and the offer when floti is missing or too old
   * there. `signal` stops a check under way: the add-a-host dialog's Cancel.
   */
  check(target: { transport: HostTransport; floti?: string | undefined }, signal?: AbortSignal): Promise<HostCheck>
  /**
   * What updating added host `host` offers: as `check`, and an update for a
   * floti older than this desktop's that it can still talk to, through
   * `floti update` wherever the floti there has it. `connection` is main's
   * connection to that host now, or null.
   */
  checkUpdate(host: UpdateTarget, connection: HostConnection | null): Promise<HostCheck>
  /**
   * Does what the check with `id` offered. Rejects for an id no check gave,
   * or one used or cancelled. Each line said there is told to `progress` as
   * it goes.
   */
  install(id: string, progress?: (line: string) => void): Promise<InstallOutcome>
  /** Forgets the offer: nothing is run there. For one under way, stops waiting for it. */
  cancel(id: string): void
}

/** An install, or an update by installing over the floti there. */
interface InstallPlan {
  kind: 'install'
  transport: HostTransport
  /** The floti an update replaces, by the path the host keeps or on `PATH`. */
  floti: string | undefined
  os: FlotiOs
  /** The floti found there; null when there is none. */
  found: FlotiFound | null
}

/** A `floti update` there, over the host's connection or its login. */
interface UpdatePlan {
  kind: 'flotiUpdate'
  transport: HostTransport
  floti: string | undefined
  found: FlotiFound
  /** The added host this desktop is connected to, or null. */
  connected: { id: string; connection: HostConnection } | null
}

type Plan = InstallPlan | UpdatePlan

/** What an update for an added host is checked with. */
interface ForUpdate {
  host: UpdateTarget
  connection: HostConnection | null
}

/** What a run said last: the program's failure, its last line on standard error, or on standard output. */
const CLIXML = /^(#< CLIXML|<Objs[ >])/

export function lastLineOf(run: TransportRun): string {
  if (run.error !== undefined) return run.error
  for (const text of [run.stderr, run.stdout]) {
    const lines = text.split(/\r?\n/).map((line) => line.trimEnd())
    // PowerShell writes its progress and other streams to a redirected
    // standard error as CLIXML records, `#< CLIXML` and then `<Objs ...>`:
    // not a line anybody wrote.
    const last = lines.filter((line) => line.trim() !== '' && !CLIXML.test(line)).at(-1)
    if (last !== undefined) return last
  }
  return run.code === null ? 'The command was stopped before it said anything.' : `It exited with status ${String(run.code)}.`
}

/**
 * A check that could not run there: the last line, everything written for
 * what the last line alone cannot tell (a changed host key and an unknown one
 * end on the same line), and whether the transport's program is missing here.
 */
function failedCheck(run: TransportRun): HostCheck {
  const said = `${run.stderr}\n${run.stdout}`.trim()
  return {
    kind: 'failed',
    lastLine: lastLineOf(run),
    ...(said !== '' ? { said } : {}),
    ...(run.notFound === true ? { cause: 'transportMissing' as const } : {})
  }
}

/** The first line the login printed before `floti version`'s own line, or null when that line came first. */
export function firstLineBeforeVersion(stdout: string): string | null {
  const first = stdout
    .split(/\r?\n/)
    .map((line) => line.trimEnd())
    .find((line) => line.trim() !== '')
  if (first === undefined || parseVersionLine(first) !== null) return null
  return first
}

/** Characters `cmd` reads rather than passes on, outside double quotes. */
const CMD_READS = /[|&<>^%()]/

/**
 * The line a distro's shell is given: as it is when `cmd` (which Windows'
 * OpenSSH runs a line in, before `wsl.exe`) would pass it on unaltered, and
 * otherwise as `sh -c "echo <base64> | base64 -d | sh"`, which holds no `$`
 * for a PowerShell login to read and whose `|` are in double quotes, so the
 * line reaches the distro as it was written. It then has no standard input,
 * which no line wrapped here reads: floti's own lines go as they are.
 */
export function wslLine(line: string): string {
  if (!CMD_READS.test(line)) return line
  return `sh -c "echo ${Buffer.from(line, 'utf8').toString('base64')} | base64 -d | sh"`
}

/**
 * What a program wrote, as text: UTF-16LE when it is (what `wsl.exe` writes to
 * a pipe without `WSL_UTF8=1`, as it always does through ssh), else UTF-8.
 * The same judgement as `decode_output` in crates/host/src/bridge.rs: a
 * byte-order mark, or every other byte mostly zero, as ASCII is in UTF-16LE
 * and never in UTF-8.
 */
export function decodeOutput(bytes: Uint8Array): string {
  const pairs = Math.floor(bytes.length / 2)
  let utf16 = bytes[0] === 0xff && bytes[1] === 0xfe
  if (!utf16 && pairs > 0) {
    let highZero = 0
    let lowZero = 0
    for (let i = 0; i + 1 < bytes.length; i += 2) {
      if (bytes[i + 1] === 0) highZero += 1
      if (bytes[i] === 0) lowZero += 1
    }
    utf16 = highZero * 2 > pairs && lowZero * 4 < pairs
  }
  if (!utf16) return new TextDecoder('utf-8').decode(bytes)
  return new TextDecoder('utf-16le').decode(bytes.subarray(0, pairs * 2)).replace(/^\uFEFF/, '')
}

/** How long a check is waited on before it is given up. */
export const CHECK_PATIENCE_MS = 60_000

export function createRemoteInstaller(deps: RemoteInstallDeps): RemoteInstaller {
  const plans = new Map<string, Plan>()
  const newId = deps.newId ?? randomUUID

  const programs: TransportPrograms = {
    ...deps.programs,
    wsl: deps.programs?.wsl ?? systemWsl(deps.env ?? {})
  }
  const runThere = (
    transport: HostTransport,
    line: string,
    signal?: AbortSignal,
    progress?: (line: string) => void
  ): Promise<TransportRun> => {
    const argv = [...transportArgv(transport, programs), transport.kind === 'wsl' ? wslLine(line) : line]
    const how: RunHow = {
      ...(runsAsWritten(transport) ? { asWritten: true } : {}),
      ...(progress !== undefined ? { progress } : {})
    }
    if (Object.keys(how).length > 0) return deps.run(argv, signal, how)
    return signal === undefined ? deps.run(argv) : deps.run(argv, signal)
  }

  /** How many sessions the floti there says an update ends, or null when it cannot say. */
  const sessionsThere = async (
    transport: HostTransport,
    floti: string | undefined,
    signal: AbortSignal
  ): Promise<number | null> => {
    const asked = await runThere(transport, flotiLine(floti, 'update-stop --ask'), signal)
    if (flotiStatus(asked) === NO_HOST_EXIT) return 0
    const count = asked.stdout.trim()
    return asked.code === 0 && /^\d+$/.test(count) ? Number(count) : null
  }

  /** The OS and CPU there, or what the line said instead. */
  const systemThere = async (transport: HostTransport, signal?: AbortSignal): Promise<RemoteSystem | HostCheck> => {
    const said = await runThere(transport, SYSTEM_LINE, signal)
    const system = said.code === 0 ? parseSystemLine(said.stdout) : null
    if (system !== null) return system
    const again = await runThere(transport, SYSTEM_FALLBACK_LINE, signal)
    return (again.code === 0 ? parseSystemLine(again.stdout) : null) ?? failedCheck(said)
  }

  /** A build that was never released installs and updates nothing on another computer. */
  const neverReleased = (system: RemoteSystem): HostCheck => ({
    kind: 'noBuild',
    system,
    reason: 'This build of Floti was never released.',
    fix: 'Install Floti on that computer by hand.'
  })

  const offer = async (
    transport: HostTransport,
    floti: string | undefined,
    system: RemoteSystem,
    found: FlotiFound | null,
    signal: AbortSignal,
    talks = false
  ): Promise<HostCheck> => {
    const { os } = system
    if (os === null || !FLOTI_TARGETS.some((each) => each.os === os && each.cpu === system.cpu)) {
      return { kind: 'noBuild', system, reason: `Floti can’t run a host on ${system.label}.`, fix: 'Choose another computer.' }
    }
    if (!deps.released()) return neverReleased(system)
    const action = found === null ? 'install' : 'update'
    const id = newId()
    plans.set(id, { kind: 'install', transport, floti, os, found })
    return {
      kind: 'offer',
      id,
      offer: {
        system,
        found,
        action,
        how: 'install',
        sessions: action === 'update' ? await sessionsThere(transport, floti, signal) : null,
        talks
      }
    }
  }

  /**
   * The update a floti found there is offered, too old to talk to or, for
   * an added host's Update floti, older than this desktop's: `floti update`
   * where it has it, which ends no session the new host can take back,
   * otherwise the install command over it.
   */
  const updateOffer = async (
    transport: HostTransport,
    floti: string | undefined,
    system: RemoteSystem,
    found: FlotiFound,
    protocol: ProtocolVersionNumbers,
    signal: AbortSignal,
    talks: boolean,
    forUpdate: ForUpdate | null
  ): Promise<HostCheck> => {
    if (!hasFlotiUpdate(protocol)) return offer(transport, floti, system, found, signal, talks)
    if (!deps.released()) return neverReleased(system)
    const id = newId()
    const connection = forUpdate?.connection ?? null
    const connected = forUpdate !== null && connection !== null ? { id: forUpdate.host.id, connection } : null
    plans.set(id, { kind: 'flotiUpdate', transport, floti, found, connected })
    return {
      kind: 'offer',
      id,
      offer: { system, found, action: 'update', how: 'flotiUpdate', sessions: null, talks }
    }
  }

  /** Whether a floti this desktop talks to is offered an update: only for an added host's Update floti, and only when older. */
  const olderForUpdate = (found: FlotiFound, forUpdate: ForUpdate | null): boolean =>
    forUpdate !== null && hostFlotiOlder(found.version, deps.version)

  /**
   * floti where the install scripts put it, on a login whose PATH does not
   * have it: judged as a floti on PATH is, and kept by its full path. Null
   * when there is none there.
   */
  const standaloneThere = async (
    transport: HostTransport,
    os: FlotiOs,
    signal: AbortSignal,
    forUpdate: ForUpdate | null
  ): Promise<HostCheck | null> => {
    const probed = await runThere(transport, standaloneProbeLine(os), signal)
    if (probed.error !== undefined || probed.code !== 0) return null
    const there = parseStandaloneProbe(probed.stdout)
    if (there === null || flotiPathProblem(there.path) !== null) return null
    const { protocolNumbers, os: builtFor, cpu, ...named } = there.found
    const verdict = judgeProtocol(protocolNumbers, deps.protocol)
    const system = systemOfBuild(builtFor, cpu)
    if (verdict === 'newer') return { kind: 'newer', found: named, ours: formatProtocol(deps.protocol), desktop: deps.version }
    if (verdict === 'ok' && !olderForUpdate(named, forUpdate)) {
      return { kind: 'ready', found: named, system, floti: there.path }
    }
    return updateOffer(transport, there.path, system, named, protocolNumbers, signal, verdict === 'ok', forUpdate)
  }

  /** What is on that computer; with `forUpdate`, an older floti there is offered an update too. */
  const inspect = async (
    { transport, floti }: { transport: HostTransport; floti?: string | undefined },
    signal: AbortSignal,
    forUpdate: ForUpdate | null
  ): Promise<HostCheck> => {
    const asked = await runThere(transport, flotiLine(floti, 'version'), signal)
    if (asked.error !== undefined) return failedCheck(asked)
    const found = asked.code === 0 ? parseVersionLine(asked.stdout) : null
    if (found !== null) {
      // floti's connection goes where its version line went: anything the
      // login printed before it would land in the middle of the handshake.
      const printed = firstLineBeforeVersion(asked.stdout)
      if (printed !== null) return { kind: 'failed', lastLine: printed, cause: 'loginOutput' }
      const { protocolNumbers, os, cpu, ...named } = found
      const verdict = judgeProtocol(protocolNumbers, deps.protocol)
      if (verdict === 'newer') {
        return { kind: 'newer', found: named, ours: formatProtocol(deps.protocol), desktop: deps.version }
      }
      if (verdict === 'ok' && !olderForUpdate(named, forUpdate)) {
        return { kind: 'ready', found: named, system: systemOfBuild(os, cpu) }
      }
      return updateOffer(transport, floti, systemOfBuild(os, cpu), named, protocolNumbers, signal, verdict === 'ok', forUpdate)
    }
    const said = `${asked.stderr}\n${asked.stdout}`
    // A floti from before `floti version`: too old, whatever it is.
    const old = flotiStatus(asked) === USAGE_EXIT && /^usage: floti /m.test(said)
    if (!old && !saysNotFound(asked.code, said)) return failedCheck(asked)
    const system = await systemThere(transport, signal)
    if ('kind' in system) return system
    if (!old) {
      if (floti === undefined && system.os !== null) {
        const there = await standaloneThere(transport, system.os, signal, forUpdate)
        if (there !== null) return there
      }
      return offer(transport, floti, system, null, signal)
    }
    const short = await runThere(transport, flotiLine(floti, '--version'), signal)
    const version = (short.code === 0 ? parseShortVersion(short.stdout) : null) ?? 'of unknown version'
    return offer(transport, floti, system, { version, protocol: null }, signal)
  }

  /** `inspect`, given up at `signal` or once the check's patience runs out. */
  const boundedInspect = async (
    target: { transport: HostTransport; floti?: string | undefined },
    signal: AbortSignal | undefined,
    forUpdate: ForUpdate | null
  ): Promise<HostCheck> => {
    const patience = new AbortController()
    const timer = setTimer(() => patience.abort(), CHECK_PATIENCE_MS)
    try {
      const both = signal === undefined ? patience.signal : AbortSignal.any([signal, patience.signal])
      const check = await inspect(target, both, forUpdate)
      if (!patience.signal.aborted) return check
      return { kind: 'failed', lastLine: 'It did not answer within a minute.' }
    } finally {
      clearTimer(timer)
    }
  }

  /** Installs and updates waited on now, by offer id: `cancel` stops waiting. */
  const waiting = new Map<string, AbortController>()
  const setTimer = deps.setTimeout ?? ((run, ms) => setTimeout(run, ms))
  const clearTimer = deps.clearTimeout ?? ((timer) => clearTimeout(timer as ReturnType<typeof setTimeout>))

  const stoppedAfter = (ran: TransportRun): InstallOutcome => ({
    ok: null,
    ended: 'stoppedWaiting',
    lastLine: lastSaid(ran)
  })

  /**
   * The floti there once the install command has run: the one on `PATH`, for
   * a host kept without a path, when that is not the floti found before it;
   * else the one where the scripts put it, by its full path. Null when there
   * is neither.
   */
  const installedFloti = async (
    plan: InstallPlan,
    signal: AbortSignal
  ): Promise<{ floti?: string; version: string } | null> => {
    if (plan.floti === undefined) {
      const asked = await runThere(plan.transport, flotiLine(undefined, 'version'), signal)
      const found = asked.code === 0 ? parseVersionLine(asked.stdout) : null
      if (found !== null && found.version !== plan.found?.version) return { version: found.version }
    }
    const probed = await runThere(plan.transport, standaloneProbeLine(plan.os), signal)
    const there = probed.code === 0 ? parseStandaloneProbe(probed.stdout) : null
    if (there === null || flotiPathProblem(there.path) !== null) return null
    return { floti: there.path, version: there.found.version }
  }

  /** floti.dev's install command, run there over the login, then for a preview `floti update --preview`. */
  const install = async (
    plan: InstallPlan,
    signal: AbortSignal,
    progress: (line: string) => void
  ): Promise<InstallOutcome> => {
    const { transport, found } = plan
    if (found !== null) {
      progress('Stopping the host…')
      const stop = await runThere(transport, flotiLine(plan.floti, 'update-stop --stop'), signal)
      if (signal.aborted) return stoppedAfter(stop)
      // No host running there is nothing to stop; a floti too old to stop
      // itself for an update is replaced as it runs.
      const status = flotiStatus(stop)
      if (status !== 0 && status !== NO_HOST_EXIT && status !== USAGE_EXIT) {
        return { ok: false, step: 'stop', lastLine: lastLineOf(stop) }
      }
    }
    progress('Installing…')
    const ran = await runThere(transport, installCommand(plan.os, deps.site ?? INSTALL_SITE), signal, progress)
    if (signal.aborted) return stoppedAfter(ran)
    const there = await installedFloti(plan, signal)
    if (signal.aborted) return stoppedAfter(ran)
    const status = flotiStatus(ran)
    const setUp = status === 0 || status === SETUP_AT_NEXT_SIGN_IN_EXIT
    if (!setUp || there === null) {
      // The command runs setup once floti is in place.
      const placed = there !== null && there.version !== found?.version
      return { ok: false, step: placed ? 'setup' : 'install', lastLine: lastLineOf(ran) }
    }
    deps.log(`host: installed floti ${there.version} there`)
    if (isPreview(deps.version)) {
      const updated = await runThere(transport, flotiLine(there.floti, `update --preview ${deps.version}`), signal, progress)
      if (signal.aborted) return stoppedAfter(updated)
      if (updated.code !== 0) return { ok: false, step: 'update', lastLine: lastLineOf(updated) }
    }
    return {
      ok: true,
      ...(there.floti !== undefined ? { floti: there.floti } : {}),
      startsAtNextSignIn: status === SETUP_AT_NEXT_SIGN_IN_EXIT
    }
  }

  /**
   * `floti update` over the host's login, its output told as it goes: it went
   * well, the host relaunched on the new floti, when it exits 0; nothing was
   * newer when it exits `UPDATE_UP_TO_DATE_EXIT`. A floti from before
   * `--preview` is brought to its channel's newest first.
   */
  const updateOverLogin = async (
    plan: UpdatePlan,
    signal: AbortSignal,
    progress: (line: string) => void
  ): Promise<InstallOutcome> => {
    const update = (args: string): Promise<TransportRun> =>
      runThere(plan.transport, flotiLine(plan.floti, args), signal, progress)
    const preview = isPreview(deps.version)
    if (preview && (compareVersions(plan.found.version, UPDATE_PREVIEW_SINCE) ?? 0) < 0) {
      const first = await update('update --floti-only')
      if (signal.aborted) return stoppedAfter(first)
      const status = flotiStatus(first)
      if (status !== 0 && status !== UPDATE_UP_TO_DATE_EXIT) return { ok: false, step: 'update', lastLine: lastLineOf(first) }
    }
    const ran = await update(preview ? `update --preview ${deps.version}` : 'update --floti-only')
    if (signal.aborted) return stoppedAfter(ran)
    const status = flotiStatus(ran)
    if (status === UPDATE_UP_TO_DATE_EXIT) return { ok: null, ended: 'upToDate', lastLine: lastLineOf(ran) }
    if (status !== 0) return { ok: false, step: 'update', lastLine: lastLineOf(ran) }
    deps.log('host: floti update ran there over its login')
    return { ok: true, ...(plan.floti !== undefined ? { floti: plan.floti } : {}), startsAtNextSignIn: false }
  }

  /** The outcome of an update that relaunched the host: it went well once the host connects again on a newer floti. */
  const afterRelaunch = async (
    plan: UpdatePlan,
    id: string,
    signal: AbortSignal,
    progress: (line: string) => void,
    lastLine: string | null
  ): Promise<InstallOutcome> => {
    progress('Waiting for the host to connect…')
    const version = await deps.hostVersionAfter(id, signal)
    if (version === null) return { ok: null, ended: 'stoppedWaiting', lastLine }
    if ((compareVersions(version, plan.found.version) ?? 0) <= 0) {
      return { ok: null, ended: 'unconfirmed', lastLine: `The host connected again as ${version}.` }
    }
    deps.log(`host: floti update ran there; its host connected again on floti ${version}`)
    return { ok: true, ...(plan.floti !== undefined ? { floti: plan.floti } : {}), startsAtNextSignIn: false }
  }

  /**
   * Has the host look for a new floti now (`update:check`), and when its
   * channel has one, run `floti update` (`update:install`) and follows it.
   * The check puts a newer floti in place itself and relaunches the host,
   * which may end the connection before either request is answered.
   */
  const updateOverConnection = async (
    plan: UpdatePlan,
    { id, connection }: NonNullable<UpdatePlan['connected']>,
    signal: AbortSignal,
    progress: (line: string) => void
  ): Promise<InstallOutcome> => {
    progress('Looking for a new version…')
    let state: P.UpdateState | null
    try {
      state = await untilAborted(connection.request('update:check', null), signal)
    } catch (error) {
      if (error instanceof HostConnectionEnded) return afterRelaunch(plan, id, signal, progress, null)
      return { ok: false, step: 'update', lastLine: error instanceof Error ? error.message : String(error) }
    }
    if (state === null) return { ok: null, ended: 'stoppedWaiting', lastLine: null }
    // A floti it does not keep up to date can still be told to update itself.
    if (state.unavailable !== null) return updateOverLogin(plan, signal, progress)
    // An update already running there is followed; asking again starts nothing.
    if (state.installing === null) {
      if (state.failed !== null) return { ok: false, step: 'update', lastLine: state.failed }
      if (state.newest === null || (compareVersions(state.newest, state.running) ?? 0) <= 0) {
        return { ok: null, ended: 'upToDate', lastLine: null }
      }
    }
    const end = await followUpdate(connection, {
      signal,
      progress,
      graceMs: deps.graceMs ?? RELAUNCH_GRACE_MS,
      setTimeout: setTimer,
      clearTimeout: clearTimer
    })
    if (end.kind === 'failed') return { ok: false, step: 'update', lastLine: end.lastLine }
    if (end.kind === 'stopped') return { ok: null, ended: 'stoppedWaiting', lastLine: end.lastLine }
    if (end.kind === 'quiet') return { ok: null, ended: 'unconfirmed', lastLine: end.lastLine }
    return afterRelaunch(plan, id, signal, progress, end.lastLine)
  }

  const carryOut = (plan: Plan, signal: AbortSignal, progress: (line: string) => void): Promise<InstallOutcome> => {
    if (plan.kind === 'install') return install(plan, signal, progress)
    // A preview is named by its version, which only a line over the login can do.
    if (plan.connected === null || isPreview(deps.version)) return updateOverLogin(plan, signal, progress)
    return updateOverConnection(plan, plan.connected, signal, progress)
  }

  return {
    check: (target, signal) => boundedInspect(target, signal, null),

    checkUpdate: (host, connection) => boundedInspect(host, undefined, { host, connection }),

    async install(id, progress = () => undefined) {
      const plan = plans.get(id)
      if (plan === undefined) throw new Error('That offer is no longer open. Check the host again.')
      plans.delete(id)
      // Waited on until it ends, `cancel` stops waiting, or the patience runs out.
      const stop = new AbortController()
      waiting.set(id, stop)
      const timer = setTimer(() => stop.abort(), deps.patienceMs ?? UPDATE_PATIENCE_MS)
      try {
        return await carryOut(plan, stop.signal, progress)
      } finally {
        clearTimer(timer)
        waiting.delete(id)
      }
    },

    cancel(id) {
      plans.delete(id)
      waiting.get(id)?.abort()
    }
  }
}

/** What a run that was stopped had said last, or null when it said nothing. */
function lastSaid(run: TransportRun): string | null {
  const said = `${run.stderr}\n${run.stdout}`.trim()
  return said === '' ? null : lastLineOf(run)
}

/** What `request` answers, or null once `signal` aborts first. */
function untilAborted<T>(request: Promise<T>, signal: AbortSignal): Promise<T | null> {
  return new Promise((done, fail) => {
    const stop = (): void => done(null)
    if (signal.aborted) stop()
    else signal.addEventListener('abort', stop, { once: true })
    request.then(done, fail).finally(() => signal.removeEventListener('abort', stop))
  })
}

/** How following a `floti update` over a host's connection ended. */
export type FollowEnd =
  /** The connection ended: as the host's relaunch ends it. */
  | { kind: 'ended'; lastLine: string | null }
  /** The update failed (`installFailed`), or the host refused `update:install`. */
  | { kind: 'failed'; lastLine: string }
  /** The update ended its run and the connection outlived the grace: no relaunch was seen. */
  | { kind: 'quiet'; lastLine: string | null }
  /** The wait was stopped. */
  | { kind: 'stopped'; lastLine: string | null }

export interface FollowOptions {
  /** Stops the wait. */
  signal: AbortSignal
  /** Told each step the update says, as it says it. */
  progress: (line: string) => void
  /** How long an update that ended its run is given for the connection to end. */
  graceMs: number
  setTimeout: (run: () => void, ms: number) => unknown
  clearTimeout: (timer: unknown) => void
}

/**
 * Asks the host to run `floti update` (`update:install`) and follows it on
 * `update:state` until it ends:
 *
 * - The connection ending is `ended`: the host relaunching on the new floti
 *   ends it, after its answer or before, and so would a link that dropped,
 *   which only the next connection tells apart.
 * - `installFailed` is `failed`, with its line; so is a refused
 *   `update:install`.
 * - `installing` going back to none with no failure is not an end by
 *   itself: the old host still tells its state while it stops for the
 *   relaunch, and may tell the update's end before the connection ends. It
 *   is given `graceMs` for the connection to end, and is `quiet` after that.
 * - `signal` aborting is `stopped`.
 */
export function followUpdate(
  connection: Pick<HostConnection, 'subscribe' | 'request' | 'ended'>,
  options: FollowOptions
): Promise<FollowEnd> {
  return new Promise((done) => {
    let settled = false
    let started = false
    let lastLine: string | null = null
    let grace: unknown = null
    let subscription: HostSubscription | null = null
    const settle = (end: FollowEnd): void => {
      if (settled) return
      settled = true
      subscription?.unsubscribe()
      if (grace !== null) options.clearTimeout(grace)
      options.signal.removeEventListener('abort', stop)
      done(end)
    }
    const stop = (): void => settle({ kind: 'stopped', lastLine })
    const hear = (state: P.UpdateState): void => {
      if (state.installing !== null) {
        started = true
        if (state.installing.line !== lastLine) {
          lastLine = state.installing.line
          options.progress(lastLine)
        }
        return
      }
      if (!started) return
      if (state.installFailed !== null) {
        settle({ kind: 'failed', lastLine: state.installFailed })
        return
      }
      grace ??= options.setTimeout(() => settle({ kind: 'quiet', lastLine }), options.graceMs)
    }
    if (options.signal.aborted) {
      stop()
      return
    }
    options.signal.addEventListener('abort', stop, { once: true })
    // Subscribed first, so no step between the start and the first state is missed.
    subscription = connection.subscribe('update:state', { snapshot: hear, event: hear, error: () => undefined })
    if (settled) subscription.unsubscribe()
    void connection.ended.then(() => settle({ kind: 'ended', lastLine }))
    connection.request('update:install', null).catch((error: unknown) => {
      if (error instanceof HostConnectionEnded) settle({ kind: 'ended', lastLine })
      else settle({ kind: 'failed', lastLine: error instanceof Error ? error.message : String(error) })
    })
  })
}

/** The most of a run's output kept: its last lines are what is shown. */
const KEPT = 64 * 1024

/**
 * A word on a Windows command line, quoted the way a program's own C runtime
 * splits it back: as it is when it holds no blank or quote, else in double
 * quotes with each quote, and the backslashes before one, escaped.
 */
export function windowsArgument(word: string): string {
  if (word !== '' && !/[\s"]/.test(word)) return word
  let quoted = '"'
  let slashes = 0
  for (const char of word) {
    if (char === '\\') {
      slashes += 1
      continue
    }
    quoted += char === '"' ? '\\'.repeat(slashes * 2 + 1) + '"' : '\\'.repeat(slashes) + char
    slashes = 0
  }
  return `${quoted}${'\\'.repeat(slashes * 2)}"`
}

/** How `spawnTransportRun` starts a program. */
export interface TransportSpawnOptions {
  env: NodeJS.ProcessEnv
  stdio: ['pipe', 'pipe', 'pipe']
  windowsHide: true
  /** Set for a run as written: the command line is the arguments as given. */
  windowsVerbatimArguments?: true
  argv0?: string
}

/**
 * Runs a transport for real: the program and its arguments without a shell,
 * windowless, with `env` as it is (the user's ssh finds their config, keys and
 * agent), and its standard input closed at once.
 *
 * A run as written (this PC's `wsl.exe`) gets `WSL_UTF8=1` and, on Windows, a
 * command line built here: every word before the last quoted as its program's
 * runtime reads it (`windowsArgument`), and the last, the distro's line,
 * appended as it is. Elsewhere the line is one more argument. What it writes
 * is read as UTF-16LE when it is (`decodeOutput`).
 */
export function spawnTransportRun(
  spawn: (command: string, args: string[], options: TransportSpawnOptions) => ChildProcess,
  env: NodeJS.ProcessEnv,
  platform: NodeJS.Platform = process.platform
): RunTransport {
  return (argv, signal, how) =>
    new Promise((done) => {
      const [program, ...args] = argv as [string, ...string[]]
      const out: Buffer[] = []
      const err: Buffer[] = []
      const text = (chunks: Buffer[]): string => {
        const all = Buffer.concat(chunks)
        // The last lines are what is shown; an even cut keeps UTF-16 whole.
        return decodeOutput(all.length > KEPT ? all.subarray(all.length - KEPT) : all)
      }
      const keep = (chunks: Buffer[], chunk: Buffer | string): void => {
        chunks.push(typeof chunk === 'string' ? Buffer.from(chunk) : chunk)
        let size = chunks.reduce((sum, each) => sum + each.length, 0)
        while (chunks.length > 1 && size - (chunks[0]?.length ?? 0) >= KEPT) size -= chunks.shift()?.length ?? 0
      }
      let settled = false
      const finish = (run: TransportRun): void => {
        if (settled) return
        settled = true
        signal?.removeEventListener('abort', stop)
        done(run)
      }
      const failedToRun = (error: unknown): TransportRun => ({
        code: null,
        stdout: text(out),
        stderr: text(err),
        error: couldNotRun(program, error),
        ...((error as NodeJS.ErrnoException).code === 'ENOENT' ? { notFound: true } : {})
      })
      let child: ChildProcess | null = null
      // The run this PC started, by its own process: nothing else is stopped.
      // It answers at once, though a process it started may still hold its pipes.
      const stop = (): void => {
        child?.kill()
        child?.stdout?.destroy()
        child?.stderr?.destroy()
        finish({ code: null, stdout: text(out), stderr: text(err) })
      }
      if (signal?.aborted === true) {
        finish({ code: null, stdout: '', stderr: '' })
        return
      }
      signal?.addEventListener('abort', stop, { once: true })
      const options: TransportSpawnOptions = { env, stdio: ['pipe', 'pipe', 'pipe'], windowsHide: true }
      let spawnArgs = args
      if (how?.asWritten === true) {
        options.env = { ...env, WSL_UTF8: '1' }
        if (platform === 'win32') {
          // Node quotes nothing with verbatim arguments, so each word but the
          // line is quoted here, the program's own name included.
          options.windowsVerbatimArguments = true
          options.argv0 = windowsArgument(program)
          spawnArgs = args.map((word, at) => (at === args.length - 1 ? word : windowsArgument(word)))
        }
      }
      try {
        child = spawn(program, spawnArgs, options)
      } catch (error) {
        finish(failedToRun(error))
        return
      }
      let told: string | null = null
      child.stdout?.on('data', (chunk: Buffer | string) => {
        keep(out, chunk)
        if (how?.progress === undefined) return
        // Whole lines only: a line still being written is told once it ends.
        const written = text(out)
        const last = written
          .slice(0, written.lastIndexOf('\n') + 1)
          .split(/\r?\n/)
          .map((line) => line.trim())
          .filter((line) => line !== '')
          .at(-1)
        if (last !== undefined && last !== told) {
          told = last
          how.progress(last)
        }
      })
      child.stderr?.on('data', (chunk: Buffer | string) => keep(err, chunk))
      child.once('error', (error) => finish(failedToRun(error)))
      child.once('close', (code: number | null) => finish({ code, stdout: text(out), stderr: text(err) }))
      // A program that has gone before its input is closed is no error.
      child.stdin?.on('error', () => undefined)
      child.stdin?.end()
    })
}

function couldNotRun(program: string, error: unknown): string {
  const code = (error as NodeJS.ErrnoException).code
  return `Floti could not run ${program} on this PC (${code ?? (error as Error).message}).`
}
