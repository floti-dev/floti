import type { JSX } from 'react'
import { useCallback, useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react'
import { cn, HostLostBanner, ShellLostBar } from '@floti/ui'
import type { TerminalHost } from '../terminal'
import { TerminalBars } from './TerminalBars'
import type { HostLost } from './TerminalPane'
import { estimateGrid } from './terminals'
import { terminalPrefs } from './termprefs'
import { getShell, mountShell, onShellsChange, reopenShell, shellLost, shellRuns, terminalShellKey } from './pterms'
import { LOCAL_HOST_KEY } from '@floti/core/types'
import { LOCAL_HOST_NAME } from './host/sessions'

export interface TerminalTabPaneProps {
  /** The panel's own id - `PaneRef`'s, and the shell's registry key. */
  id: number
  /** The folder the shell opens in. */
  path: string
  /** The host's id of the terminal the panel shows, once it has one: joined rather than opened. */
  pterm?: number | undefined
  /** When that terminal started, as its host lists it; absent where it does not say. */
  startedAtMs?: number | undefined
  /** The panel shows this terminal of the host's from now on. */
  onOpened?: (id: number, pterm: number) => void
  /** Whether this is the panel the user is looking at. */
  active: boolean
  windowsBuild: number | null
  /** The host the folder is on, by id; this PC's when absent. */
  host?: string | undefined
  /** That host's name, for the bar a lost shell shows; this PC's host's when absent. */
  hostName?: string | undefined
  /** The link to that host is down or not up yet, said as a session's panel says it (`TerminalPane`). */
  hostLost?: HostLost | undefined
}

/**
 * A terminal's panel: a plain shell in a folder, with no `claude` in it: a new
 * one, or one that is open on the host already, from this device or another.
 *
 * The shell is a project shell's sibling rather than a session - no row, no
 * history, no notification (see main/pterm.ts) - opened `separate` so a second
 * terminal panel on one folder is a second shell. It lives in pterms.ts and
 * outlives this component; what closing the panel does to it is `App.tsx`'s.
 *
 * Drawn the way a session's terminal is (`TerminalPane`): edge to edge in its
 * pane's body, on the terminal's own fixed ground, with no chrome of its own.
 * Which executable runs is the `terminalShell` setting. A shell that went with
 * the host it ran in keeps its screen, dimmed, under a bar offering a new one.
 * While its host on another computer cannot be reached the panel waits as a
 * session's does, and a terminal not drawn yet is joined once the host comes.
 */
export function TerminalTabPane({
  id,
  path,
  pterm,
  startedAtMs,
  onOpened,
  active,
  windowsBuild,
  host = LOCAL_HOST_KEY,
  hostName = LOCAL_HOST_NAME,
  hostLost
}: TerminalTabPaneProps): JSX.Element {
  const boxRef = useRef<HTMLDivElement>(null)
  const [mounted, setMounted] = useState<TerminalHost | null>(null)
  // Read as the shell mounts: a panel is told its terminal's id once, by its own opening.
  const latest = useRef({ pterm, startedAtMs, onOpened, active })
  useLayoutEffect(() => {
    latest.current = { pterm, startedAtMs, onOpened, active }
  })
  const key = terminalShellKey(id)
  const [failed, setFailed] = useState(false)
  const lost = useSyncExternalStore(onShellsChange, () => shellLost(key, host)) || failed
  const waiting = !lost && hostLost !== undefined

  useEffect(() => {
    const box = boxRef.current
    if (!box) return
    const grid = estimateGrid(box)
    let shown = true
    const { pterm: joined, startedAtMs: since } = latest.current
    mountShell(path, box, {
      ...(joined === undefined ? {} : { join: { id: joined, startedAtMs: since ?? null } }),
      windowsBuild,
      cols: grid.cols,
      rows: grid.rows,
      key: terminalShellKey(id),
      focus: false,
      host
    }).then(
      (opened) => {
        if (opened === null || !shown) return
        setMounted(opened.host)
        // By now, and not as it was asked for: another panel may have come to the front.
        if (latest.current.active) opened.host.term.focus()
        latest.current.onOpened?.(id, opened.id)
      },
      // A terminal that is gone has its panel closed by the host's list, and one
      // that could not open says why in the log.
      (error: unknown) => console.warn(`terminal: ${(error as Error).message}`)
    )
    return () => {
      shown = false
    }
  }, [id, path, windowsBuild, host])

  // While its host is away keys reach nothing and are not kept, as in a session's panel.
  useEffect(() => {
    const shell = getShell(key, host)
    if (!shell || !shellRuns(key, host)) return
    shell.term.options.disableStdin = waiting
    shell.term.options.cursorBlink = !waiting && terminalPrefs().cursorBlink
    if (waiting) shell.term.blur()
    // `mounted`: a terminal that comes while its host is away is waiting too.
  }, [waiting, mounted, key, host])

  // Hidden, its box was 0x0 and every resize in the meantime was skipped.
  useEffect(() => {
    if (!active) return
    const shell = getShell(terminalShellKey(id), host)
    if (!shell) return
    shell.refit()
    shell.term.focus()
  }, [active, id, host])

  const newShell = useCallback(() => {
    const box = boxRef.current
    if (!box) return
    const grid = estimateGrid(box)
    setFailed(false)
    reopenShell(path, box, { windowsBuild, cols: grid.cols, rows: grid.rows, key, host }).then(
      (opened) => {
        if (opened === null) return
        setMounted(opened.host)
        latest.current.onOpened?.(id, opened.id)
        if (latest.current.active) opened.host.term.focus()
      },
      (error: unknown) => {
        // The bar stays, to try again from.
        setFailed(true)
        console.warn(`terminal: ${(error as Error).message}`)
      }
    )
  }, [id, path, windowsBuild, key, host])

  return (
    <div className="flex h-full w-full flex-col overflow-hidden bg-terminal" data-terminal-tab={id}>
      {waiting && (
        <HostLostBanner
          hostName={hostLost.hostName}
          lastLine={hostLost.lastLine}
          tryLine={hostLost.tryLine}
          onReconnect={hostLost.onReconnect}
        />
      )}
      {lost && <ShellLostBar hostName={hostName} onNewShell={newShell} />}
      {/* A wrapper rather than padding on the terminal's container, for the
          reason `TerminalPane` gives: xterm measures that container's box. */}
      <div
        data-terminal-lost={lost ? true : undefined}
        data-terminal-waiting={waiting ? true : undefined}
        role="group"
        aria-label={waiting ? 'Terminal, waiting for its host' : 'Terminal'}
        className={cn('relative min-h-0 flex-1 p-2.5', (lost || waiting) && 'opacity-60')}
      >
        <div ref={boxRef} className="h-full w-full" />
        <TerminalBars host={mounted} />
      </div>
    </div>
  )
}
