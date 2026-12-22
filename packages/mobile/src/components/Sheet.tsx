import type { ReactNode } from 'react'
import { View } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { makeStyles, space } from '../theme'
import { IconButton } from './IconButton'
import { Text } from './Text'

interface SheetProps {
  title: string
  /** Goes back to what the sheet showed before. */
  onBack?: (() => void) | undefined
  children: ReactNode
}

/** What is in a sheet: its title, and the rest under it, clear of the phone's edge. */
export function Sheet({ title, onBack, children }: SheetProps) {
  const styles = useStyles()
  const { bottom } = useSafeAreaInsets()
  return (
    <View style={[styles.sheet, { paddingBottom: Math.max(space.xl, bottom + space.md) }]}>
      <View style={[styles.head, onBack && styles.headBack]}>
        {onBack && <IconButton icon="back" label="Back" onPress={onBack} />}
        <Text size="heading" accessibilityRole="header" style={styles.title}>
          {title}
        </Text>
      </View>
      {children}
    </View>
  )
}

const useStyles = makeStyles(() => ({
  sheet: { gap: space.lg, paddingHorizontal: space.xl, paddingTop: space.xl },
  head: { flexDirection: 'row', alignItems: 'center' },
  // The arrow's own room to the touch reaches past what is under it.
  headBack: { marginLeft: -14, marginVertical: -13 },
  title: { flex: 1 }
}))
