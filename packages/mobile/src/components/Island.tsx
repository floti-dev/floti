import { Children, Fragment, type ReactNode } from 'react'
import { Pressable, View } from 'react-native'
import { makeStyles, radius, space } from '../theme'
import { Icon } from './Icon'
import { Text } from './Text'

/** A raised group with a hairline edge, and a hairline between its rows. */
export function Island({ children }: { children: ReactNode }) {
  const styles = useStyles()
  return (
    <View style={styles.island}>
      {Children.toArray(children).map((child, index) => (
        // The rows are the island's own and keep their places.
        <Fragment key={index}>
          {index > 0 && <View style={styles.line} />}
          {child}
        </Fragment>
      ))}
    </View>
  )
}

/** A group of a page under its name in capitals. `mark` stands before the name. */
export function Section({ title, mark, children }: { title: string; mark?: ReactNode; children: ReactNode }) {
  const styles = useStyles()
  return (
    <View style={styles.section}>
      <View style={styles.title}>
        {mark}
        <Text size="label" tone="fgSubtle" numberOfLines={1} accessibilityRole="header" style={styles.name}>
          {title}
        </Text>
      </View>
      {children}
    </View>
  )
}

interface RowProps {
  title: string
  detail?: string
  /** The detail is words, and no machine's. */
  words?: boolean
  /** What is at its left, and at its right before the chevron. */
  mark?: ReactNode
  children?: ReactNode
  onPress: () => void
}

/** One line of an island that opens a page. */
export function Row({ title, detail, words = false, mark, children, onPress }: RowProps) {
  const styles = useStyles()
  return (
    <Pressable
      accessibilityRole="button"
      onPress={onPress}
      style={({ pressed }) => [styles.row, pressed && styles.pressed]}
    >
      {mark}
      <View style={styles.text}>
        <Text numberOfLines={1}>{title}</Text>
        {detail !== undefined && (
          <Text size="meta" tone="fgSubtle" mono={!words} numberOfLines={1}>
            {detail}
          </Text>
        )}
      </View>
      {children}
      <Icon name="chevron" size={16} tone="fgSubtle" />
    </Pressable>
  )
}

/** One thing known, by its name: `value` is machine data. */
export function Fact({ label, value }: { label: string; value: string }) {
  const styles = useStyles()
  return (
    <View style={styles.fact}>
      <Text size="secondary" tone="fgMuted">
        {label}
      </Text>
      <Text size="small" mono selectable style={styles.value}>
        {value}
      </Text>
    </View>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  island: {
    backgroundColor: colors.surface,
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: radius.island,
    overflow: 'hidden'
  },
  line: { height: 1, backgroundColor: colors.border },
  section: { gap: 10 },
  title: { flexDirection: 'row', alignItems: 'center', gap: space.sm, paddingHorizontal: space.xs },
  name: { flexShrink: 1 },
  row: {
    minHeight: 58,
    flexDirection: 'row',
    alignItems: 'center',
    gap: space.md,
    paddingVertical: space.sm,
    paddingLeft: space.lg,
    paddingRight: space.md
  },
  pressed: { backgroundColor: colors.hover },
  text: { flex: 1, minWidth: 0 },
  fact: {
    flexDirection: 'row',
    justifyContent: 'space-between',
    alignItems: 'baseline',
    gap: space.lg,
    paddingHorizontal: space.lg,
    paddingVertical: space.md
  },
  value: { flexShrink: 1, textAlign: 'right' }
}))
