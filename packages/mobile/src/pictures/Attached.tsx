import { Pressable, ScrollView, View } from 'react-native'
import { type Picture, PictureView } from '../../modules/pictures/src'
import { Icon } from '../components/Icon'
import { Spinner } from '../components/Spinner'
import { useStore } from '../hosts'
import { makeStyles, radius, space } from '../theme'
import type { Attachment } from './attachment'
import { boxOf, type Size } from './box'

/** The pictures that go with what is being written, each with a way to take it out. */
export function Attached({ pictures, onRemove }: { pictures: readonly Attachment[]; onRemove: (key: string) => void }) {
  const styles = useStyles()
  return (
    <ScrollView horizontal keyboardShouldPersistTaps="handled" showsHorizontalScrollIndicator={false} contentContainerStyle={styles.row}>
      {pictures.map(({ key, thumb }, index) => (
        <View key={key}>
          <Local thumb={thumb} size={TILE} label={`Picture ${index + 1} of ${pictures.length}`} />
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={`Remove picture ${index + 1}`}
            hitSlop={{ top: 4, right: 4, bottom: 20, left: 20 }}
            onPress={() => onRemove(key)}
            style={({ pressed }) => [styles.remove, pressed && styles.pressed]}
          >
            <Icon name="close" size={14} />
          </Pressable>
        </View>
      ))}
    </ScrollView>
  )
}

/** The pictures of a message on its way, at the right as its text is. */
export function Going({ pictures }: { pictures: readonly Attachment[] }) {
  const styles = useStyles()
  return (
    <ScrollView
      horizontal
      nestedScrollEnabled
      showsHorizontalScrollIndicator={false}
      style={styles.going}
      contentContainerStyle={[styles.row, styles.atEnd]}
    >
      {pictures.map(({ key, thumb }, index) => (
        <Local key={key} thumb={thumb} size={null} label={`Picture ${index + 1} of ${pictures.length}`} />
      ))}
    </ScrollView>
  )
}

/** A picture that is on the phone, in a box of `size`, or of its own shape. */
function Local({ thumb, size, label }: { thumb: Attachment['thumb']; size: Size | null; label: string }) {
  const styles = useStyles()
  const picture = useStore(thumb) as Picture | null
  return (
    <View accessible accessibilityRole="image" accessibilityLabel={label} style={[styles.box, size ?? boxOf(picture ?? {})]}>
      {picture ? (
        <PictureView picture={picture} fills style={styles.fill} />
      ) : (
        <View style={styles.waiting}>
          <Spinner />
        </View>
      )}
    </View>
  )
}

const TILE: Size = { width: 72, height: 72 }

const useStyles = makeStyles(({ colors }) => ({
  row: { gap: space.sm, flexGrow: 1 },
  going: { alignSelf: 'stretch' },
  atEnd: { justifyContent: 'flex-end' },
  box: {
    justifyContent: 'center',
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: radius.island,
    backgroundColor: colors.surfaceSunken,
    overflow: 'hidden'
  },
  fill: { flex: 1 },
  waiting: { alignSelf: 'center' },
  remove: {
    position: 'absolute',
    top: 4,
    right: 4,
    width: 24,
    height: 24,
    alignItems: 'center',
    justifyContent: 'center',
    borderWidth: 1,
    borderColor: colors.borderStrong,
    borderRadius: 12,
    backgroundColor: colors.surfaceRaised
  },
  pressed: { backgroundColor: colors.active }
}))
