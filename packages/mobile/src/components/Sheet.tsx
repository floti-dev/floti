import type { ReactNode } from 'react'
import { Platform, View } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { makeStyles, space } from '../theme'
import { OnSheet } from './ground'
import { IconButton } from './IconButton'
import { Text } from './Text'

interface SheetProps {
  title: string
  /** A line under the title, and what stands before both. */
  detail?: string
  mark?: ReactNode
  /** Goes back to what the sheet showed before. */
  onBack?: (() => void) | undefined
  children: ReactNode
}

/** What is in a sheet: its title, and the rest under it, clear of the phone's edge. */
export function Sheet({ title, detail, mark, onBack, children }: SheetProps) {
  const styles = useStyles()
  const { bottom } = useSafeAreaInsets()
  // An iPhone makes the sheet that much higher itself.
  const clear = Platform.OS === 'ios' ? 0 : bottom
  return (
    <OnSheet value={true}>
      <View style={[styles.sheet, { paddingBottom: Math.max(space.xl, clear + space.md) }]}>
        <View style={[styles.head, mark != null && styles.headMark, onBack && styles.headBack]}>
          {onBack && <IconButton icon="back" label="Back" onPress={onBack} />}
          {mark}
          <View style={styles.title}>
            <Text size="title" accessibilityRole="header">
              {title}
            </Text>
            {detail !== undefined && (
              <Text size="small" tone="fgMuted">
                {detail}
              </Text>
            )}
          </View>
        </View>
        {children}
      </View>
    </OnSheet>
  )
}

const useStyles = makeStyles(() => ({
  sheet: { gap: space.lg, paddingHorizontal: space.xl, paddingTop: space.xl },
  head: { flexDirection: 'row', alignItems: 'center' },
  headMark: { gap: space.md },
  // The arrow's own room to the touch reaches past what is under it.
  headBack: { marginLeft: -space.md, marginVertical: -10 },
  title: { flex: 1 }
}))
