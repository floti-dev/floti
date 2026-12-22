import CASCADIA_MONO from '@expo-google-fonts/cascadia-mono/400Regular/CascadiaMono_400Regular.ttf'
import { Asset } from 'expo-asset'
import { File } from 'expo-file-system'
import { useEffect, useRef, useState } from 'react'
import { AppState, StyleSheet, View } from 'react-native'
import { WebView } from 'react-native-webview'
import { Text } from '../../components/Text'
import { useStore } from '../../hosts'
import { fitToPhone } from '../../native/storage'
import type { HostRuntime } from '../../runtime/types'
import { makeStyles, space, useReducedMotion } from '../../theme'
import { clock } from '../clock'
import { KeysRow } from './KeysRow'
import { bytesOf } from './keys'
import { readFromPage, type ToPage } from './messages'
import { PAGE } from './page.generated'
import { type Held, Screen } from './screen'

let font: Promise<string> | null = null

/** The terminal's font, from the app itself. */
function readFont(): Promise<string> {
  font ??= Asset.fromModule(CASCADIA_MONO)
    .downloadAsync()
    .then(({ localUri }) => {
      if (localUri === null) throw new Error('The terminal font is not in the app')
      return new File(localUri).base64()
    })
    .catch((error: unknown) => {
      font = null
      // The phone's own mono draws the letters; what it lacks is spaced to the grid all the same.
      console.warn('Failed reading the terminal font:', error)
      return ''
    })
  return font
}

let fit: Promise<boolean> | null = null

/** What the user last chose, for every terminal. */
function readFit(): Promise<boolean> {
  fit ??= fitToPhone.load().catch(() => false)
  return fit
}

function keepFit(on: boolean): void {
  fit = Promise.resolve(on)
  fitToPhone.save(on).catch((error: unknown) => console.warn('Failed keeping how terminals are laid out:', error))
}

interface TerminalProps {
  host: HostRuntime
  sessionId: number
  /** Whether the session can be typed into now. */
  live: boolean
  /** Whether the user is looking at it, with no page over it. The session is followed, and has the phone's size, only then. */
  showing: boolean
  /** Told what screen there is to see, and with null when this goes away. */
  onHeld: (held: Held | null) => void
}

/**
 * A session's terminal: its screen at a size to read, to drag, and to pinch or
 * double tap for its whole width, or laid out for the phone, over the keys a
 * prompt takes. The last screen stays while nobody looks at it.
 */
export function Terminal({ host, sessionId, live, showing, onHeld }: TerminalProps) {
  const styles = useStyles()
  const reduced = useReducedMotion()
  const inFront = useInFront()
  const web = useRef<WebView<object>>(null)
  /** Counts the pages: Android ends one that is short of memory, and another takes its place. */
  const [page, setPage] = useState(0)
  const [post] = useState(() => (message: ToPage) => web.current?.postMessage(JSON.stringify(message)))
  const [screen] = useState(() => new Screen(host, sessionId, clock, post))
  const ended = useStore(screen.ended)
  const held = useStore(screen.held)
  const fits = useStore(screen.fits)
  const canFit = useStore(screen.canFit)
  const application = useRef(false)
  /** Whether the page has begun, and can be sent a screen. */
  const ready = useRef(false)
  const looking = showing && inFront
  const lookingNow = useRef(looking)

  useEffect(() => onHeld(held), [held, onHeld])
  useEffect(() => () => onHeld(null), [onHeld])
  useEffect(() => {
    lookingNow.current = looking
    if (!looking) return
    if (ready.current) screen.open()
    return () => screen.close()
  }, [looking, screen])
  useEffect(() => post({ type: 'motion', on: !reduced }), [post, reduced])

  const loaded = async () => {
    const page = web.current
    const [read, fit] = await Promise.all([readFont(), readFit()])
    if (page === null || web.current !== page) return
    post({ type: 'start', font: read, motion: !reduced })
    ready.current = true
    application.current = false
    screen.fit(fit)
    if (lookingNow.current) screen.open()
  }
  const again = () => {
    ready.current = false
    screen.lost()
    setPage((count) => count + 1)
  }
  return (
    <View style={styles.terminal}>
      <View style={styles.ground}>
        <WebView<object>
          key={page}
          ref={web}
          source={SOURCE}
          onMessage={({ nativeEvent }) => {
            const message = readFromPage(nativeEvent.data)
            if (message?.type === 'loaded') void loaded()
            else if (message?.type === 'drawn') screen.drawn(message.id)
            else if (message?.type === 'room') screen.roomFor(message)
            else if (message?.type === 'arrows') application.current = message.application
          }}
          // Every address comes to the next line: one outside this list would be opened in the browser.
          originWhitelist={ANYWHERE}
          onShouldStartLoadWithRequest={({ url }) => url === 'about:blank'}
          setSupportMultipleWindows={false}
          javaScriptCanOpenWindowsAutomatically={false}
          allowFileAccess={false}
          domStorageEnabled={false}
          thirdPartyCookiesEnabled={false}
          incognito
          cacheEnabled={false}
          mixedContentMode="never"
          geolocationEnabled={false}
          hideKeyboardAccessoryView
          textInteractionEnabled={false}
          scrollEnabled={false}
          bounces={false}
          overScrollMode="never"
          setBuiltInZoomControls={false}
          textZoom={100}
          onRenderProcessGone={again}
          onContentProcessDidTerminate={again}
          style={styles.page}
          accessibilityLabel="Terminal"
        />
        {ended && held === null && (
          <View style={styles.none}>
            <Text size="strong" style={styles.centered}>
              This session has ended
            </Text>
          </View>
        )}
        {ended && held !== null && (
          <View style={styles.ended}>
            <Text size="small" tone="fgMuted">
              Terminal closed
            </Text>
          </View>
        )}
      </View>
      <KeysRow
        live={live && !ended}
        fits={fits}
        canFit={canFit}
        onFit={(on) => {
          keepFit(on)
          screen.fit(on)
        }}
        onKey={(key) => screen.press(bytesOf(key, application.current))}
      />
    </View>
  )
}

/** Whether the app is in front, a system sheet over it or not. */
function useInFront(): boolean {
  const [inFront, setInFront] = useState(AppState.currentState !== 'background')
  useEffect(() => {
    const following = AppState.addEventListener('change', (state) => setInFront(state !== 'background'))
    return () => following.remove()
  }, [])
  return inFront
}

const SOURCE = { html: PAGE, baseUrl: 'about:blank' }
const ANYWHERE = ['*']

/** The terminal's ground is its own in every theme (DESIGN.md, "Foreign-ground islands"). */
const GROUND = '#11121a'

const useStyles = makeStyles(({ colors }) => ({
  terminal: { flex: 1 },
  ground: { flex: 1, backgroundColor: GROUND },
  page: { flex: 1, backgroundColor: GROUND },
  none: {
    ...StyleSheet.absoluteFill,
    alignItems: 'center',
    gap: space.md,
    paddingTop: 56,
    paddingHorizontal: space.xxl,
    backgroundColor: colors.bg
  },
  centered: { textAlign: 'center' },
  ended: {
    position: 'absolute',
    left: 0,
    right: 0,
    bottom: 0,
    paddingHorizontal: space.lg,
    paddingVertical: space.md,
    backgroundColor: colors.surfaceRaised,
    borderTopWidth: 1,
    borderTopColor: colors.borderStrong
  }
}))
