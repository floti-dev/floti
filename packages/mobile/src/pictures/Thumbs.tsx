import { use, useCallback, useEffect, useState, useSyncExternalStore } from 'react'
import { type LayoutChangeEvent, type NativeScrollEvent, type NativeSyntheticEvent, PixelRatio, Pressable, ScrollView, View } from 'react-native'
import { PictureView } from '../../modules/pictures/src'
import { Text } from '../components/Text'
import { useStore } from '../hosts'
import { loaderOf } from '../native/pictures'
import { useAppNavigation } from '../navigation/types'
import type { HostRuntime } from '../runtime/types'
import { makeStyles, radius, space } from '../theme'
import { boxOf, inSight, PAGE_MOST, THUMB, thumbMost } from './box'
import { PicturesContext, SeenContext } from './context'
import type { PictureOf } from './of'

interface ThumbsProps {
  /** The key of the chat's row they are of. */
  row: string
  pictures: readonly PictureOf[]
  /** They stand at the right, as what the user says does. */
  atEnd: boolean
}

/** The pictures of a row, side by side in boxes that are there before they are. A tap opens one. */
export function Thumbs({ row, pictures, atEnd }: ThumbsProps) {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const chat = use(PicturesContext)
  const seen = use(SeenContext)
  const onScreen = useSyncExternalStore(
    seen.subscribe,
    useCallback(() => seen.get().has(row), [seen, row])
  )
  const [view, setView] = useState({ from: 0, width: 0 })
  if (!chat) return null
  const { host, sessionId } = chat
  const near = inSight(pictures.map((picture) => boxOf(picture).width), GAP, view.from, view.width)
  const scrolled = ({ nativeEvent }: NativeSyntheticEvent<NativeScrollEvent>) => {
    const from = nativeEvent.contentOffset.x
    setView((now) => ({ ...now, from }))
  }
  const laidOut = ({ nativeEvent }: LayoutChangeEvent) => {
    const { width } = nativeEvent.layout
    setView((now) => ({ ...now, width }))
  }
  return (
    <ScrollView
      horizontal
      nestedScrollEnabled
      showsHorizontalScrollIndicator={false}
      keyboardShouldPersistTaps="handled"
      onScroll={scrolled}
      scrollEventThrottle={100}
      onLayout={laidOut}
      style={styles.strip}
      contentContainerStyle={[styles.row, atEnd && styles.atEnd]}
    >
      {pictures.map((picture, index) => (
        <Thumb
          key={`${picture.blockId} ${picture.index}`}
          host={host}
          sessionId={sessionId}
          picture={picture}
          label={pictures.length === 1 ? 'Picture' : `Picture ${index + 1} of ${pictures.length}`}
          wanted={onScreen && (near[index] ?? false)}
          onOpen={() => navigation.navigate('Pictures', { hostId: host.id, sessionId, pictures, index })}
        />
      ))}
    </ScrollView>
  )
}

interface ThumbProps {
  host: HostRuntime
  sessionId: number
  picture: PictureOf
  label: string
  /** Whether it is on the screen. */
  wanted: boolean
  onOpen: () => void
}

function Thumb({ host, sessionId, picture, label, wanted, onOpen }: ThumbProps) {
  const styles = useStyles()
  const shown = usePicture(host, sessionId, picture, 'thumb', wanted)
  if (shown.state === 'refused') {
    return (
      <View style={[styles.box, styles.refused]}>
        <Text size="small" tone="fgMuted" style={styles.reason}>
          {shown.reason}
        </Text>
      </View>
    )
  }
  return (
    <Pressable accessibilityRole="imagebutton" accessibilityLabel={label} onPress={onOpen} style={[styles.box, boxOf(picture)]}>
      {shown.state === 'shown' && <PictureView picture={shown.picture} fills style={styles.fill} />}
    </Pressable>
  )
}

/** How a picture of a session's chat stands, decoded for its thumbnail or for a page, and read while it is `wanted`. */
export function usePicture(host: HostRuntime, sessionId: number, { blockId, index, width, height }: PictureOf, as: 'thumb' | 'page', wanted: boolean) {
  const loader = loaderOf(host)
  const at = { sessionId, blockId, index }
  const most = as === 'page' ? PAGE_MOST : thumbMost({ width, height }, PixelRatio.get())
  useEffect(() => {
    if (!wanted) return
    return loader.want({ sessionId, blockId, index }, as === 'page' ? PAGE_MOST : thumbMost({ width, height }, PixelRatio.get()))
  }, [loader, sessionId, blockId, index, width, height, as, wanted])
  return useStore(loader.shown(at, most))
}

const GAP = space.sm

const useStyles = makeStyles(({ colors }) => ({
  strip: { height: THUMB },
  row: { gap: GAP, flexGrow: 1 },
  atEnd: { justifyContent: 'flex-end' },
  box: {
    height: THUMB,
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: radius.island,
    backgroundColor: colors.surfaceSunken,
    overflow: 'hidden'
  },
  // Wide enough for a sentence, and as high as the picture would be.
  refused: { width: 176, justifyContent: 'center', paddingHorizontal: space.md },
  reason: { textAlign: 'center' },
  fill: { flex: 1 }
}))
