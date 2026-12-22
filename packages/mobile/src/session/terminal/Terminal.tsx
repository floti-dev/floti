import CASCADIA_MONO from '@expo-google-fonts/cascadia-mono/400Regular/CascadiaMono_400Regular.ttf'
import { Asset } from 'expo-asset'
import { File } from 'expo-file-system'
import { useEffect, useRef, useState } from 'react'
import { View } from 'react-native'
import Animated, { FadeIn, FadeOut } from 'react-native-reanimated'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { WebView } from 'react-native-webview'
import { Button } from '../../components/Button'
import { Text } from '../../components/Text'
import type { HostRuntime } from '../../runtime/types'
import { makeStyles, motion, radius, space, useReducedMotion } from '../../theme'
import { clock } from '../clock'
import { readFromPage, type ToPage } from './messages'
import { PAGE } from './page.generated'
import { Screen } from './screen'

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
  sessionId: number
  /** Told when there is a screen to see, and with false when this goes away. */
  onBegun: (begun: boolean) => void
}

/**
 * A session's terminal, to look at: its screen at its own size, scaled to the
 * phone, to pinch and drag. It is followed only while this is there.
 */
export function Terminal({ host, sessionId, onBegun }: TerminalProps) {
  const styles = useStyles()
  const reduced = useReducedMotion()
  const { bottom } = useSafeAreaInsets()
  const web = useRef<WebView<object>>(null)
  const [zoomed, setZoomed] = useState(false)
  /** Counts the pages: Android ends one that is short of memory, and another takes its place. */
  const [page, setPage] = useState(0)
  const [post] = useState(() => (message: ToPage) => web.current?.postMessage(JSON.stringify(message)))
  const [screen] = useState(() => new Screen(host, sessionId, clock, post))
  const [ended, setEnded] = useState(false)

  useEffect(() => {
    const stops = [
      screen.ended.subscribe(() => setEnded(screen.ended.get())),
      screen.begun.subscribe(() => onBegun(screen.begun.get()))
    ]
    return () => {
      for (const stop of stops) stop()
      screen.close()
      onBegun(false)
    }
  }, [screen, onBegun])
  useEffect(() => post({ type: 'motion', on: !reduced }), [post, reduced])

  const loaded = async () => {
    const page = web.current
    const read = await readFont()
    if (page === null || web.current !== page) return
    post({ type: 'start', font: read, motion: !reduced })
    screen.open()
  }
  const again = () => {
    screen.close()
    setZoomed(false)
    setPage((count) => count + 1)
  }
  return (
    <View style={styles.ground}>
      <WebView<object>
        key={page}
        ref={web}
        source={SOURCE}
        onMessage={({ nativeEvent }) => {
          const message = readFromPage(nativeEvent.data)
          if (message?.type === 'loaded') void loaded()
          else if (message?.type === 'drawn') screen.drawn(message.id)
          else if (message?.type === 'zoomed') setZoomed(message.on)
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
      {ended && (
        <View style={[styles.ended, { paddingBottom: space.md + bottom }]}>
          <Text size="small" tone="fgMuted">
            The terminal closed. This is its last screen.
          </Text>
        </View>
      )}
      {zoomed && (
        <Animated.View
          entering={reduced ? undefined : FadeIn.duration(motion.quick)}
          exiting={reduced ? undefined : FadeOut.duration(motion.quick)}
          style={[styles.fit, { bottom: space.md + bottom }]}
        >
          <Button small label="Fit width" onPress={() => post({ type: 'fit' })} />
        </Animated.View>
      )}
    </View>
  )
}

const SOURCE = { html: PAGE, baseUrl: 'about:blank' }
const ANYWHERE = ['*']

/** The terminal's ground is its own in every theme (DESIGN.md, "Foreign-ground islands"). */
const GROUND = '#11121a'

const useStyles = makeStyles(({ colors }) => ({
  ground: { flex: 1, backgroundColor: GROUND },
  page: { flex: 1, backgroundColor: GROUND },
  fit: { position: 'absolute', right: space.md, borderRadius: radius.well, backgroundColor: colors.surfaceRaised },
  ended: {
    position: 'absolute',
    left: 0,
    right: 0,
    bottom: 0,
    paddingHorizontal: space.lg,
    paddingTop: space.md,
    backgroundColor: colors.surfaceRaised,
    borderTopWidth: 1,
    borderTopColor: colors.borderStrong
  }
}))
