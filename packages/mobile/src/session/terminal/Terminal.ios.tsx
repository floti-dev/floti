import CASCADIA_MONO from '@expo-google-fonts/cascadia-mono/400Regular/CascadiaMono_400Regular.ttf'
import { Asset } from 'expo-asset'
import { File } from 'expo-file-system'
import { type ReactNode, useEffect, useMemo, useRef, useState } from 'react'
import { View } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { WebView } from 'react-native-webview'
import { useStore } from '../../hosts'
import type { HostRuntime, TerminalId } from '../../runtime/types'
import { OnSheet } from '../../components/ground'
import { makeStyles, radius, useReducedMotion, useTheme } from '../../theme'
import { Pinned } from '../Pager'
import { type Strip, StripView } from '../Strip'
import { clock } from '../clock'
import { KeysRow } from './KeysRow'
import { bytesOf } from './keys'
import { terminalColors } from './look'
import { readFromPage, type ToPage } from './messages'
import { PAGE } from './page.generated'
import { Ended, keepFit, readFit, useInFront } from './parts'
import { Screen } from './screen'
import type { Held } from './size'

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

interface TerminalProps {
  host: HostRuntime
  /** Whose it is, a session's or a plain one. Another page is made for another. */
  terminal: TerminalId
  /** Whether the session can be typed into now. */
  live: boolean
  /** Whether the user is looking at it, with no page over it. The session is followed, and has the phone's size, only then. */
  showing: boolean
  /** The host has it no more, which its stream may never have said. It is as one that ended. */
  gone?: boolean
  /** What stands at its foot in place of the keys, for a session that has ended. */
  foot?: ReactNode
  /** What stands over the keys, or null for one that is the only page. */
  strip: Strip | null
  /** Told what screen there is to see, and with null when this goes away. */
  onHeld: (held: Held | null) => void
}

/**
 * A session's terminal: its screen at a size to read, to drag, and to pinch or
 * double tap for its whole width, or laid out for the phone, over the keys a
 * prompt takes. The last screen stays while nobody looks at it.
 */
export function Terminal({ host, terminal, live, showing, gone = false, foot = null, strip, onHeld }: TerminalProps) {
  const styles = useStyles()
  const reduced = useReducedMotion()
  const { bottom } = useSafeAreaInsets()
  const theme = useTheme()
  const colors = useMemo(() => terminalColors(theme), [theme])
  const [opened, setOpened] = useState(false)
  const unfolded = opened && strip !== null
  const inFront = useInFront()
  const web = useRef<WebView<object>>(null)
  /** Counts the pages: Android ends one that is short of memory, and another takes its place. */
  const [page, setPage] = useState(0)
  const [post] = useState(() => (message: ToPage) => web.current?.postMessage(JSON.stringify(message)))
  const [screen] = useState(() => new Screen(host, terminal, clock, post))
  const over = useStore(screen.ended)
  const ended = over || gone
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
  useEffect(() => post({ type: 'colors', colors }), [post, colors])

  const loaded = async () => {
    const page = web.current
    const [read, fit] = await Promise.all([readFont(), readFit()])
    if (page === null || web.current !== page) return
    post({ type: 'start', font: read, colors, motion: !reduced })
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
    <View style={[styles.terminal, { backgroundColor: colors.ground }]}>
      <View style={styles.terminal}>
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
          style={{ flex: 1, backgroundColor: colors.ground }}
          accessibilityLabel="Terminal"
        />
        {ended && <Ended host={host} terminal={terminal} held={held} says={!foot} />}
      </View>
      <Pinned>
        {foot || (
          <OnSheet value={true}>
            <View style={[styles.sheet, { paddingBottom: bottom }]}>
              {strip && <StripView strip={strip} open={unfolded} onOpen={setOpened} />}
              {!unfolded && (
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
              )}
            </View>
          </OnSheet>
        )}
      </Pinned>
    </View>
  )
}

const SOURCE = { html: PAGE, baseUrl: 'about:blank' }
const ANYWHERE = ['*']

const useStyles = makeStyles(({ colors }) => ({
  terminal: { flex: 1 },
  sheet: { backgroundColor: colors.surface, borderTopLeftRadius: radius.sheet, borderTopRightRadius: radius.sheet }
}))
