import type { ReactNode } from 'react'
import { Pressable, View } from 'react-native'
import { control, makeStyles, space } from '../theme'
import { Icon } from './Icon'
import { Text } from './Text'

/** Rows that belong together. They run from edge to edge of the page or the sheet, and stand on it with no box. */
export function Island({ children }: { children: ReactNode }) {
  return <View style={useStyles().island}>{children}</View>
}

/** A group of a page under its name. `mark` stands before the name. */
export function Section({ title, mark, children }: { title: string; mark?: ReactNode; children: ReactNode }) {
  const styles = useStyles()
  return (
    <View style={styles.section}>
      <View style={styles.title}>
        {mark}
        <Text size="label" tone="fgMuted" numberOfLines={1} accessibilityRole="header" style={styles.name}>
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
  /** What is at its left, and at its right before the chevron. */
  mark?: ReactNode
  children?: ReactNode
  onPress: () => void
}

/** One line of an island that opens a page. */
export function Row({ title, detail, mark, children, onPress }: RowProps) {
  const styles = useStyles()
  return (
    <Pressable
      accessibilityRole="button"
      onPress={onPress}
      style={({ pressed }) => [styles.row, detail !== undefined && styles.tall, pressed && styles.pressed]}
    >
      {({ pressed }) => (
        <>
          {mark !== undefined && <View style={styles.lead}>{mark}</View>}
          <View style={styles.text}>
            <Text numberOfLines={1}>{title}</Text>
            {detail !== undefined && (
              <Text size="small" tone="fgMuted" numberOfLines={1}>
                {detail}
              </Text>
            )}
          </View>
          {children}
          <View style={styles.chevron}>
            <Icon name="chevron" size={16} tone={pressed ? 'fgMuted' : 'fgSubtle'} />
          </View>
        </>
      )}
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

const useStyles = makeStyles(({ fills }) => ({
  island: { marginHorizontal: -space.xl },
  section: { gap: 6 },
  title: { flexDirection: 'row', alignItems: 'center', gap: 7 },
  name: { flexShrink: 1 },
  row: {
    minHeight: control.row,
    flexDirection: 'row',
    alignItems: 'center',
    gap: control.leadGap,
    paddingVertical: space.sm,
    paddingHorizontal: space.xl
  },
  tall: { minHeight: control.tallRow },
  pressed: { backgroundColor: fills.plain },
  lead: { width: control.lead, alignItems: 'center' },
  text: { flex: 1, minWidth: 0 },
  // Its point ends where the page's text does.
  chevron: { marginRight: -3 },
  fact: {
    flexDirection: 'row',
    justifyContent: 'space-between',
    alignItems: 'baseline',
    gap: space.lg,
    paddingHorizontal: space.xl,
    paddingVertical: 10
  },
  value: { flexShrink: 1, textAlign: 'right' }
}))
