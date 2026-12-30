import {
  applyPrefs,
  createTerminal,
  describeTerminal,
  type TerminalHost,
  type TerminalReport
} from '../terminal'
import { LOCAL_HOST_KEY } from '@floti/core/types'
import type { TerminalGrid } from '../../../shared/host/streams'
import { bridgeFor, eachTerminalGrid } from './bridge'
import { onTerminalPrefs, terminalPrefs } from './termprefs'

/**
 * Plain terminals' shells, owned outside React for the same reason session
 * terminals are (terminals.ts): a terminal is the state, not a rendering of it,
 * and a panel that is not on show must not take the scrollback with it.
 *
 * Keyed by folder, one shell each, created the first time its panel mounts,
 * unless it is given a key: a terminal panel's shell is keyed by the panel
 * (`terminalShellKey`) and opened `separate`, so two of them on one folder are
 * two shells.
 *
 * Each shell runs on a host: this PC's by default, or a host on another
 * computer for its folders there, opened, typed into and closed through that
 * host's own bridge (`bridgeFor`). Two hosts' shells never share a registry
 * key or a stream: a pty id is each host's own.
 */

/** The registry key of a terminal panel's shell. No folder path looks like it. */
export const terminalShellKey = (id: number): string => `terminal:${String(id)}`

interface ShellPane {
  id: number
  /** The host it runs on: `LOCAL_HOST_KEY`, or a host on another computer by id. */
  on: string
  /** The executable actually running, as the main process reported it. */
  shell: string
  /** What was asked for, when that is not what runs. Null when they agree. */
  requested: string | null
  /** Why the requested shell is not the one running. */
  problem: string | null
  host: TerminalHost
  element: HTMLDivElement
  detachData: () => void
  detachExit: () => void
  /** Whether the shell went with the host it ran in, rather than exiting. */
  lost: boolean
  /**
   * Whether its shell has exited or is lost: there is nothing left to end or to
   * keep, and its number may be another shell's by now.
   */
  ended: boolean
  /** Whether it was open on the host already, rather than opened for this pane. */
  joined: boolean
}

const panes = new Map<string, ShellPane>()

/**
 * A shell's place in the registry. This PC's paths fold case, as Windows
 * does; a host on another computer's sit behind its id, case kept.
 */
const registryKey = (key: string, host: string): string =>
  host === LOCAL_HOST_KEY ? key.toLowerCase() : `host:${encodeURIComponent(host)}/${key}`

/** One pty's stream: its id is its host's own. */
const streamKey = (host: string, id: number): string => `${host}\u0000${String(id)}`

/** Told whenever a shell is lost, or one is opened or closed in its place. */
const shellListeners = new Set<() => void>()
const shellsChanged = (): void => {
  for (const listener of shellListeners) listener()
}

/** Calls `listener` whenever a shell is lost, opened or closed; returns the unsubscribe. */
export function onShellsChange(listener: () => void): () => void {
  shellListeners.add(listener)
  return () => {
    shellListeners.delete(listener)
  }
}

/** Told of each shell that ended by itself: `key` as it was opened under, on `host`. */
export type ShellExitListener = (key: string, host: string) => void
const exitListeners = new Set<ShellExitListener>()

/**
 * Calls `listener` whenever a shell drawn here exits; returns the unsubscribe.
 * One lost with its host has not exited: its screen stays (`shellLost`).
 */
export function onShellExit(listener: ShellExitListener): () => void {
  exitListeners.add(listener)
  return () => {
    exitListeners.delete(listener)
  }
}

/**
 * Whether the shell under `key` went with the host it ran in. Its screen
 * stays, with input off, until a new shell is opened in its place
 * (`reopenShell`) or its panel closes.
 */
export function shellLost(key: string, host: string = LOCAL_HOST_KEY): boolean {
  return panes.get(registryKey(key, host))?.lost === true
}

/** What a shell's terminal takes, in the order it came: its output, and the size it has from there on. */
type Arrival = string | TerminalGrid
/** What arrived between `pterm:open` resolving and the sink attaching. */
const pending = new Map<string, Arrival[]>()
const sinks = new Map<string, (arrival: Arrival) => void>()
const arrived = (at: string, arrival: Arrival): void => {
  const sink = sinks.get(at)
  if (sink) {
    sink(arrival)
    return
  }
  const buffered = pending.get(at)
  if (buffered) buffered.push(arrival)
  else pending.set(at, [arrival])
}
eachTerminalGrid('pterm:data', (host, id, grid) => arrived(streamKey(host, id), grid))

/** The hosts whose shells' output is heard: this PC's from the start, any other from its first shell. */
const heard = new Set<string>()
function hear(host: string): void {
  if (heard.has(host)) return
  heard.add(host)
  bridgeFor(host).on('pterm:data', ({ id, data }) => arrived(streamKey(host, id), data))
}
hear(LOCAL_HOST_KEY)

/** Live font and cursor changes reach an open shell exactly as they reach a
 * session pane; see the same subscription in terminals.ts. */
onTerminalPrefs((prefs) => {
  for (const pane of panes.values()) applyPrefs(pane.host, prefs)
})

export interface MountShellOptions {
  windowsBuild: number | null
  cols: number
  rows: number
  /**
   * Open this pane under a specific executable rather than the default shell.
   * Absent means "whatever the host's `terminalShell` says", which is what
   * every pane does until someone picks otherwise.
   */
  shell?: string | null
  /**
   * The registry key, for a shell that is not its folder's one: a terminal
   * panel's (`terminalShellKey`). Absent means the path.
   */
  key?: string
  /** Whether a terminal made by this call takes the keyboard: false for a panel that is not in focus. */
  focus?: boolean
  /** A terminal that is open on the host already, as it lists it, to join rather than open another. */
  join?: { id: number; startedAtMs: number | null }
  /** The host the folder is on; this PC's when absent. */
  host?: string
}

/** What a mounted shell turned out to be, for the pane header to caption. */
export interface MountedShell {
  host: TerminalHost
  /** The host's own id of the terminal. */
  id: number
  shell: string
  requested: string | null
  problem: string | null
}

const described = (pane: ShellPane): MountedShell => ({
  host: pane.host,
  id: pane.id,
  shell: pane.shell,
  requested: pane.requested,
  problem: pane.problem
})

/**
 * Park `element` in `container` as its **only** child, refitting if it moved.
 *
 * The word "only" is the whole of this function. A shell outlives every pane
 * that shows it and gets re-parented from one box to the next, which the old
 * `appendChild` did correctly - but a box can also be handed a *different*
 * project, and then appending stacked the new project's terminal underneath the
 * one already there. What that looked like was not two terminals: the island
 * clips, so the pane painted the shell it was given first - a prompt sitting in
 * some previously-visited directory, under a header naming the project on
 * screen - with the rest spilling out of the bottom edge. Every project visited
 * added one.
 *
 * So the eviction is keyed on the container, not on the path. A box holds one
 * shell; whichever shell arrives is it, and the displaced element is left
 * parentless rather than destroyed - its process is still running and its pane
 * re-parents it back the next time that project is shown.
 */
function park(container: HTMLElement, pane: ShellPane): MountedShell {
  const moved = pane.element.parentElement !== container
  if (moved || container.childElementCount > 1) container.replaceChildren(pane.element)
  if (moved) {
    // It may have been let go of while its panel stood in a window that has closed since.
    pane.host.follow()
    pane.host.refit()
  }
  return described(pane)
}

/** The shells being opened, by registry key: a pane that asks for one meanwhile waits for it. */
const opening = new Map<string, Promise<MountedShell | null>>()
/** The keys whose shell is being replaced by a new one (`reopenShell`), until that is open or its panel closes. */
const replacing = new Set<string>()

/** Runs `open` for `key` once whatever is opening under it has. */
async function openAlone(key: string, open: () => Promise<MountedShell | null>): Promise<MountedShell | null> {
  for (let before = opening.get(key); before !== undefined; before = opening.get(key)) {
    await before.catch(() => undefined)
  }
  const opened = open()
  opening.set(key, opened)
  try {
    return await opened
  } finally {
    opening.delete(key)
  }
}

/**
 * The shell for `path`, created on first call, re-parented on later ones.
 * Async because the pty has to exist before there is an id to wire.
 */
export async function mountShell(
  path: string,
  container: HTMLElement,
  opts: MountShellOptions
): Promise<MountedShell | null> {
  const on = opts.host ?? LOCAL_HOST_KEY
  const key = registryKey(opts.key ?? path, on)
  return openAlone(key, async () => {
    const existing = panes.get(key)
    return existing ? park(container, existing) : openShell(path, container, opts, on, key)
  })
}

async function openShell(
  path: string,
  container: HTMLElement,
  opts: MountShellOptions,
  on: string,
  key: string
): Promise<MountedShell | null> {
  const bridge = bridgeFor(on)
  hear(on)
  const opened = await bridge.invoke('pterm:open', {
    path,
    cols: opts.cols,
    rows: opts.rows,
    ...(opts.shell != null && opts.shell !== '' ? { shell: opts.shell } : {}),
    ...(opts.key === undefined ? {} : { separate: true }),
    ...(opts.join === undefined ? {} : { join: opts.join })
  })
  // The pane that asked may be gone by now - a panel closed, or a project
  // switched away from while the pty was opening. Parking into a box React has
  // already dropped would take the shell out of whatever box is on screen. A
  // project's shell is found again by its folder; a panel's has no other way back,
  // so it is let go: ended, or left running where it was only joined.
  if (!container.isConnected) {
    if (opts.key !== undefined) {
      await bridge.invoke('pterm:close', { id: opened.id, ...(opts.join === undefined ? {} : { keep: true }) })
    }
    return null
  }

  const element = document.createElement('div')
  element.style.width = '100%'
  element.style.height = '100%'
  container.replaceChildren(element)

  const id = opened.id
  const stream = streamKey(on, id)
  /** What the terminal sends goes to its shell while that runs, never to one that has its number after. */
  const send = (told: () => void): void => {
    if (panes.get(key)?.ended !== true) told()
  }
  const host = createTerminal(
    element,
    {
      cols: opts.cols,
      rows: opts.rows,
      fit: true,
      focus: opts.focus ?? true,
      programClipboard: true,
      ...(opts.windowsBuild !== null ? { windowsBuild: opts.windowsBuild } : {})
    },
    {
      onInput: (data) => send(() => bridge.send('pterm:input', { id, data })),
      onResize: (cols, rows) => send(() => bridge.send('pterm:resize', { id, cols, rows })),
      onTakeSize: (cols, rows) => send(() => bridge.send('pterm:takeSize', { id, cols, rows })),
      // The clipboard and the browser are this PC's whichever host the shell runs on.
      readClipboard: () => bridgeFor(LOCAL_HOST_KEY).invoke('clipboard:read'),
      writeClipboard: async (text) => (await bridgeFor(LOCAL_HOST_KEY).invoke('clipboard:write', text)).outcome,
      openLink: (url) => void bridgeFor(LOCAL_HOST_KEY).invoke('shell:openExternal', { url })
    },
    terminalPrefs()
  )

  const sink = (arrival: Arrival): void => {
    if (typeof arrival === 'string') host.term.write(arrival)
    else host.drawnAt(arrival)
  }
  sinks.set(stream, sink)
  const buffered = pending.get(stream)
  if (buffered) {
    pending.delete(stream)
    for (const arrival of buffered) sink(arrival)
  }

  const detachExit = bridge.on('pterm:exit', (payload) => {
    if (payload.id !== id || pane.ended) return
    pane.ended = true
    pane.detachData()
    pane.detachExit()
    host.term.options.cursorBlink = false
    host.term.options.disableStdin = true
    host.term.blur()
    if (payload.lost === true) {
      pane.lost = true
      shellsChanged()
      return
    }
    for (const listener of [...exitListeners]) listener(opts.key ?? path, on)
  })

  const pane: ShellPane = {
    id,
    on,
    shell: opened.shell,
    requested: opened.requested,
    problem: opened.problem,
    host,
    element,
    detachData: () => {
      if (sinks.get(stream) !== sink) return
      sinks.delete(stream)
      pending.delete(stream)
    },
    detachExit,
    lost: false,
    ended: false,
    joined: opts.join !== undefined
  }
  panes.set(key, pane)
  shellsChanged()
  return described(pane)
}

/** A shell by its folder, or a terminal panel's by `terminalShellKey`, on `host` (this PC's by default). */
export function getShell(key: string, host: string = LOCAL_HOST_KEY): TerminalHost | undefined {
  return panes.get(registryKey(key, host))?.host
}

/** The number of the shell under `key` on its host, or null once it ended. */
export function shellNumber(key: string, host: string = LOCAL_HOST_KEY): number | null {
  const pane = panes.get(registryKey(key, host))
  return pane === undefined || pane.ended ? null : pane.id
}

/** Whether the shell under `key` is drawn here and still runs. */
export function shellRuns(key: string, host: string = LOCAL_HOST_KEY): boolean {
  return panes.get(registryKey(key, host))?.ended === false
}

/** Whether `key` has a shell drawn here, ended or not, or a new one on its way in place of the one it had. */
export function holdsShell(key: string, host: string = LOCAL_HOST_KEY): boolean {
  const at = registryKey(key, host)
  return panes.has(at) || replacing.has(at)
}

/** Whether the shell under `key` was opened by this window, rather than joined. */
export function openedByWindow(key: string, host: string = LOCAL_HOST_KEY): boolean {
  return panes.get(registryKey(key, host))?.joined === false
}

/**
 * Lets go of the shell when its own panel closes, and ends it
 * on the host it runs on, unless `keep` leaves it running there.
 */
export function disposeShell(key: string, host: string = LOCAL_HOST_KEY, keep = false): Promise<void> {
  const at = registryKey(key, host)
  replacing.delete(at)
  const pane = panes.get(at)
  if (!pane) return Promise.resolve()
  panes.delete(at)
  pane.detachData()
  pane.detachExit()
  pane.host.dispose()
  pane.element.remove()
  shellsChanged()
  if (pane.ended) return Promise.resolve()
  return bridgeFor(pane.on).invoke('pterm:close', { id: pane.id, ...(keep ? { keep } : {}) })
}

/**
 * Swap one pane's shell for another executable.
 *
 * A shell cannot change what it is running, so this is a kill and a respawn -
 * and the close is awaited rather than fired off, because a folder's own shell
 * is found by its path and the reopen would otherwise be handed the one about
 * to go. The key is held throughout (`holdsShell`): its panel stays, though its
 * host lists neither the old shell nor the new one meanwhile.
 */
export async function reopenShell(
  path: string,
  container: HTMLElement,
  opts: MountShellOptions
): Promise<MountedShell | null> {
  const on = opts.host ?? LOCAL_HOST_KEY
  const key = registryKey(opts.key ?? path, on)
  return openAlone(key, async () => {
    const closed = disposeShell(opts.key ?? path, on)
    replacing.add(key)
    // One its host would not end runs on there, listed: the new shell opens all the same.
    await closed.catch(() => undefined)
    const opened = await openShell(path, container, opts, on, key)
    replacing.delete(key)
    return opened
  })
}

/** See `describeTerminal`: a read-only tap for the real-window drivers. */
export function describeShellTerminals(): Array<TerminalReport & { path: string; shell: string }> {
  return [...panes.entries()].map(([path, pane]) => ({
    ...describeTerminal(String(pane.id), pane.host),
    path,
    shell: pane.shell
  }))
}
