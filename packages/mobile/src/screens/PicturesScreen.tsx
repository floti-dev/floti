import { useEffect, useState } from 'react'
import { useWindowDimensions, View } from 'react-native'
import { GestureDetector, usePanGesture, usePinchGesture, useSimultaneousGestures, useTapGesture } from 'react-native-gesture-handler'
import Animated, { Easing, type SharedValue, useAnimatedStyle, useSharedValue, withTiming } from 'react-native-reanimated'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { scheduleOnRN } from 'react-native-worklets'
import { PictureView } from '../../modules/pictures/src'
import { IconButton } from '../components/IconButton'
import { Spinner } from '../components/Spinner'
import { Text } from '../components/Text'
import { useHost, useHostState } from '../hosts'
import type { PageProps } from '../navigation/types'
import { fitted, type Size } from '../pictures/box'
import type { PictureOf } from '../pictures/of'
import { usePicture } from '../pictures/Thumbs'
import { held, MOST_SCALE, type Place, toggled, WHOLE, zoomed } from '../pictures/zoom'
import type { HostRuntime } from '../runtime/types'
import { control, InTheme, makeStyles, motion, PHONE_THEME, space } from '../theme'

/** Pictures of a chat. They stand on Black whatever the app is in: a picture takes nothing from a theme. */
export function PicturesScreen(props: PageProps<'Pictures'>) {
  return (
    <InTheme id={PHONE_THEME}>
      <Pages {...props} />
    </InTheme>
  )
}

/** One picture to a page: pinched or tapped twice to look closer, and swiped from one to the next. */
function Pages({ navigation, route }: PageProps<'Pictures'>) {
  const { hostId, sessionId, pictures, index: first } = route.params
  const styles = useStyles()
  const { top } = useSafeAreaInsets()
  const host = useHost(hostId)
  const [index, setIndex] = useState(first)
  return (
    <View style={[styles.screen, { paddingTop: top }]}>
      <View style={styles.bar}>
        <IconButton icon="close" label="Close" tone="fg" onPress={() => navigation.goBack()} />
        {pictures.length > 1 && (
          <Text size="secondary" accessibilityLiveRegion="polite">
            {`${index + 1} of ${pictures.length}`}
          </Text>
        )}
      </View>
      {host && <Pager host={host} sessionId={sessionId} pictures={pictures} index={index} onIndex={setIndex} />}
    </View>
  )
}

interface PagerProps {
  host: HostRuntime
  sessionId: number
  pictures: readonly PictureOf[]
  index: number
  onIndex: (index: number) => void
}

const TIMING = { duration: motion.quick, easing: Easing.bezier(...motion.curve) }

function Pager({ host, sessionId, pictures, index, onIndex }: PagerProps) {
  const styles = useStyles()
  const [page, setPage] = useState<Size>(useWindowDimensions())
  /** The sizes the pictures turned out to have, which a record may not know. */
  const [sizes, setSizes] = useState<Readonly<Record<number, Size>>>({})
  const slide = useSharedValue(-index * page.width)
  const place = useSharedValue<Place>(WHOLE)
  const shown = shownOf(sizes[index] ?? pictures[index], page)
  const last = pictures.length - 1
  useEffect(() => {
    slide.set(-index * page.width)
    // Only for another width: a swipe brings it to the page itself.
  }, [page.width, slide])

  const pan = usePanGesture({
    minDistance: 6,
    onUpdate: ({ changeX, changeY, numberOfPointers }) => {
      'worklet'
      const { scale, x, y } = place.get()
      if (scale > 1) place.set(held({ scale, x: x + changeX, y: y + changeY }, shown, page))
      else if (numberOfPointers === 1) {
        const next = slide.get() + changeX
        const past = next > 0 || next < -last * page.width
        slide.set(slide.get() + (past ? changeX / 3 : changeX))
      }
    },
    onDeactivate: ({ velocityX }) => {
      'worklet'
      const moved = slide.get() + index * page.width
      if (moved === 0) return
      const by = Math.abs(moved) > page.width / 3 || (Math.abs(velocityX) > 500 && velocityX * moved > 0) ? -Math.sign(moved) : 0
      const to = Math.min(last, Math.max(0, index + by))
      slide.set(withTiming(-to * page.width, TIMING))
      if (to !== index) scheduleOnRN(onIndex, to)
    }
  })
  const pinch = usePinchGesture({
    onUpdate: ({ scaleChange, focalX, focalY }) => {
      'worklet'
      const now = place.get()
      const to = Math.min(MOST_SCALE, Math.max(1, now.scale * scaleChange))
      place.set(held(zoomed(now, to, { x: focalX - page.width / 2, y: focalY - page.height / 2 }), shown, page))
    }
  })
  const twice = useTapGesture({
    numberOfTaps: 2,
    maxDistance: 12,
    onActivate: ({ x, y }) => {
      'worklet'
      place.set(withTiming(toggled(place.get(), { x: x - page.width / 2, y: y - page.height / 2 }, shown, page), TIMING))
    }
  })
  const gesture = useSimultaneousGestures(pan, pinch, twice)
  // With TalkBack no finger swipes or pinches here: it has the two ways as actions, on a view that stays.
  const now = usePicture(host, sessionId, pictures[index] as PictureOf, 'page', true)
  const turn = (by: number) => {
    const to = index + by
    if (to < 0 || to > last) return
    place.set(WHOLE)
    slide.set(withTiming(-to * page.width, TIMING))
    onIndex(to)
  }
  const slid = useAnimatedStyle(() => ({ transform: [{ translateX: slide.get() }] }))
  return (
    <GestureDetector gesture={gesture}>
      <View
        accessible
        accessibilityRole="image"
        accessibilityLabel={`Picture ${index + 1} of ${pictures.length}${now.state === 'refused' ? `. ${now.reason}` : ''}`}
        accessibilityActions={[
          ...(index < last ? [{ name: 'next', label: 'Next picture' }] : []),
          ...(index > 0 ? [{ name: 'previous', label: 'Previous picture' }] : [])
        ]}
        onAccessibilityAction={({ nativeEvent }) => turn(nativeEvent.actionName === 'next' ? 1 : -1)}
        style={styles.pager}
        onLayout={({ nativeEvent: { layout } }) => setPage({ width: layout.width, height: layout.height })}
      >
        <Animated.View style={[styles.pages, slid]} importantForAccessibility="no-hide-descendants">
          {pictures.map((picture, each) =>
            // The next one either way is read before it is swiped to.
            Math.abs(each - index) > 1 ? null : (
              <View key={each} style={[styles.page, page, { left: each * page.width }]}>
                <Page
                  host={host}
                  sessionId={sessionId}
                  picture={picture}
                  page={page}
                  size={sizes[each]}
                  onSize={(size) => setSizes((now) => ({ ...now, [each]: size }))}
                  place={each === index ? place : null}
                />
              </View>
            )
          )}
        </Animated.View>
      </View>
    </GestureDetector>
  )
}

interface PictureProps {
  host: HostRuntime
  sessionId: number
  picture: PictureOf
  page: Size
  size: Size | undefined
  onSize: (size: Size) => void
  /** How the one on the screen is zoomed. */
  place: SharedValue<Place> | null
}

function Page({ host, sessionId, picture, page, size, onSize, place }: PictureProps) {
  const whole = usePicture(host, sessionId, picture, 'page', true)
  const thumb = usePicture(host, sessionId, picture, 'thumb', false)
  const online = useHostState(host)?.state === 'online'
  const now = whole.state === 'shown' ? whole.picture : null
  useEffect(() => {
    if (now) onSize({ width: now.width, height: now.height })
    // Once for each picture there is.
  }, [now])
  const placed = useAnimatedStyle(() => {
    const { scale, x, y } = place?.get() ?? WHOLE
    return { transform: [{ translateX: x }, { translateY: y }, { scale }] }
  })
  if (whole.state === 'refused') {
    return (
      <Text tone="fgMuted" style={{ textAlign: 'center', paddingHorizontal: space.xxl }}>
        {whole.reason}
      </Text>
    )
  }
  // The small one stands in for it until it is there.
  const drawn = now ?? (thumb.state === 'shown' ? thumb.picture : null)
  if (!drawn) return online ? <Spinner /> : null
  return (
    <Animated.View style={[shownOf(size ?? picture, page), placed]}>
      <PictureView picture={drawn} style={{ flex: 1 }} />
    </Animated.View>
  )
}

/** How large a picture is on its page when it is shown whole. One of an unknown size has the page. */
function shownOf(picture: Partial<Size> | undefined, page: Size): Size {
  const { width, height } = picture ?? {}
  return width && height ? fitted({ width, height }, page) : page
}

const useStyles = makeStyles(({ colors }) => ({
  screen: { flex: 1, backgroundColor: colors.bg },
  bar: { minHeight: control.header, flexDirection: 'row', alignItems: 'center', gap: space.xs, paddingHorizontal: space.xs },
  pager: { flex: 1, overflow: 'hidden' },
  pages: { flex: 1 },
  page: { position: 'absolute', top: 0, alignItems: 'center', justifyContent: 'center', overflow: 'hidden' }
}))
