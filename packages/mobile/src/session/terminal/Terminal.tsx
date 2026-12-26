import { useEffect, useMemo, useState } from 'react'
import { AppState, View } from 'react-native'
import { TerminalView } from '../../../modules/terminal/src'
import { useStore } from '../../hosts'
import { terminalTextSize } from '../../native/storage'
import { coreTerminal } from '../../native/terminals'
import type { HostRuntime } from '../../runtime/types'
import { makeStyles } from '../../theme'
import { clock } from '../clock'
import { KeysRow } from './KeysRow'
import { leaveTerminals, returnToTerminals, terminalOf } from './live'
import { Ended, GROUND, keepFit, readFit, useInFront } from './parts'
import type { Held } from './size'

/** The size to read at until the user chose one, in dp. */
const TEXT_SIZE = 12.5

let textSize: number | null = null

/** What the user last pinched a terminal's text to, for every terminal. */
async function readTextSize(): Promise<number> {
  textSize ??= (await terminalTextSize.load().catch(() => null)) ?? TEXT_SIZE
  return textSize
}

function keepTextSize(size: number): void {
  textSize = size
  terminalTextSize.save(size).catch((error: unknown) => console.warn('Failed keeping the terminal’s text size:', error))
}

AppState.addEventListener('change', (state) => {
  if (state === 'background') leaveTerminals()
  else if (state === 'active') returnToTerminals()
})

interface TerminalProps {
  host: HostRuntime
  sessionId: number
  /** Whether the session can be typed into now. */
  live: boolean
  /** Whether the user is looking at it, with no page over it. The session has the phone's size only then. */
  showing: boolean
  /** Told what screen there is to see, and with null when this goes away. */
  onHeld: (held: Held | null) => void
}

/**
 * A session's terminal, drawn by the phone itself: its text at a size to read,
 * to drag, and to pinch or double tap for its whole width, or laid out for the
 * phone, over the keys a prompt takes. The core keeps it when this goes away.
 */
export function Terminal({ host, sessionId, live, showing, onHeld }: TerminalProps) {
  const styles = useStyles()
  const inFront = useInFront()
  const shown = useMemo(() => ({ host: host.id, kind: 'session', id: sessionId }) as const, [host, sessionId])
  const terminal = terminalOf(host, sessionId, clock, coreTerminal(host.id, shown))
  const ended = useStore(terminal.ended)
  const held = useStore(terminal.held)
  const fits = useStore(terminal.fits)
  const canFit = useStore(terminal.canFit)
  /** The text's size, once what the user chose is known. */
  const [size, setSize] = useState<number | null>(null)
  const looking = showing && inFront && size !== null

  useEffect(() => {
    let gone = false
    void Promise.all([readFit(), readTextSize()]).then(([fit, size]) => {
      if (gone) return
      terminal.fit(fit)
      setSize(size)
    })
    return () => {
      gone = true
    }
  }, [terminal])
  useEffect(() => onHeld(held), [held, onHeld])
  useEffect(() => () => onHeld(null), [onHeld])
  useEffect(() => {
    if (!looking) return
    terminal.look(true)
    return () => terminal.look(false)
  }, [looking, terminal])

  return (
    <View style={styles.terminal}>
      <View style={styles.ground}>
        {size !== null && (
          <TerminalView
            terminal={shown}
            showing={looking}
            fits={fits}
            textSize={size}
            onRoom={({ nativeEvent: { cols, rows } }) => terminal.roomFor({ cols, rows })}
            onTextSize={({ nativeEvent }) => {
              setSize(nativeEvent.size)
              keepTextSize(nativeEvent.size)
            }}
            style={styles.terminal}
          />
        )}
        {ended && <Ended hasScreen={held !== null} />}
      </View>
      <KeysRow
        live={live && !ended}
        fits={fits}
        canFit={canFit}
        onFit={(on) => {
          keepFit(on)
          terminal.fit(on)
        }}
        onKey={(key) => terminal.press(key)}
      />
    </View>
  )
}

const useStyles = makeStyles(() => ({
  terminal: { flex: 1 },
  ground: { flex: 1, backgroundColor: GROUND }
}))
