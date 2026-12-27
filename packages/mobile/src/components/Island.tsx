import type { ReactNode } from 'react'
import { Pressable, View } from 'react-native'
import { control, makeStyles, space } from '../theme'
import { Icon } from './Icon'
import { Text } from './Text'

/** Rows that belong together. They run from edge to edge of the page or the sheet, and stand on it with no box. */
export function Island({ children }: { children: ReactNode }) {
  return <View style={useStyles().island}>{children}</View>
}

interface SectionProps {
  title: string
  /** What stands before the name, and how many there are, after it. */
  mark?: ReactNode
  count?: number
  /** What can be done with the group, at the line's end. */
  action?: ReactNode
  children: ReactNode
}

/** A group of a page under its name. */
export function Section({ title, mark, count, action, children }: SectionProps) {
  const styles = useStyles()
  return (
    <View style={styles.section}>
      <View style={styles.title}>
        {mark}
        <Text size="label" tone="fgMuted" numberOfLines={1} accessibilityRole="header" style={styles.name}>
          {title}
        </Text>
        {count !== undefined && (
          <Text size="small" tone="fgSubtle">
            {count}
          </Text>
        )}
        {action !== undefined && <View style={styles.action}>{action}</View>}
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
  /** What it is set to, or how many there are. */
  value?: string | undefined
  /** It opens a choice of what it is set to, and not a page. */
  chooses?: boolean
  /** It is about the row over it, whose name it begins under. */
  inner?: boolean
  /** What it leads to is away. It still leads there. */
  away?: boolean
  onPress: () => void
}

/** One line of an island that opens a page or a choice. */
export function Row({ title, detail, mark, children, value, chooses = false, inner = false, away = false, onPress }: RowProps) {
  const styles = useStyles()
  return (
    <Pressable
      accessibilityRole="button"
      onPress={onPress}
      style={({ pressed }) => [styles.row, detail !== undefined && styles.tall, inner && styles.inner, pressed && styles.pressed]}
    >
      {({ pressed }) => (
        <>
          {mark !== undefined && <View style={styles.lead}>{mark}</View>}
          <View style={styles.text}>
            <Text tone={away ? 'off' : 'fg'} numberOfLines={1}>
              {title}
            </Text>
            {detail !== undefined && (
              <Text size="small" tone={away ? 'off' : 'fgMuted'} numberOfLines={1}>
                {detail}
              </Text>
            )}
          </View>
          {children}
          {value !== undefined && (
            <Text size="value" tone={away ? 'off' : 'fgMuted'} numberOfLines={1}>
              {value}
            </Text>
          )}
          <View style={styles.chevron}>
            <Icon name={chooses ? 'collapse' : 'chevron'} size={16} tone={away ? 'off' : pressed ? 'fgMuted' : 'fgSubtle'} />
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
      <Text tone="fgMuted">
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
  // As high as it is to a finger, it leaves the line as low as any. Its glyph ends where the page's text does.
  action: { marginLeft: 'auto', marginVertical: -space.md, marginRight: -space.md },
  row: {
    minHeight: control.row,
    flexDirection: 'row',
    alignItems: 'center',
    gap: control.leadGap,
    paddingVertical: space.sm,
    paddingHorizontal: space.xl
  },
  tall: { minHeight: control.tallRow },
  inner: { paddingLeft: space.xl + control.lead + control.leadGap },
  pressed: { backgroundColor: fills.plain },
  lead: { width: control.lead, alignItems: 'center' },
  text: { flex: 1, minWidth: 0 },
  // Its point ends where the page's text does.
  chevron: { marginRight: -3 },
  fact: {
    flexDirection: 'row',
    minHeight: control.formRow,
    justifyContent: 'space-between',
    alignItems: 'center',
    gap: space.lg,
    paddingHorizontal: space.xl,
    paddingVertical: space.sm
  },
  value: { flexShrink: 1, textAlign: 'right' }
}))
