import type { ReactNode } from 'react'
import { View } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { makeStyles, space } from '../theme'
import { IconButton } from './IconButton'
import { Text } from './Text'
import { useAppNavigation } from '../navigation/types'

interface PageHeaderProps {
  title: string
  /** A line under the title, in mono: where the page's subject is. */
  detail?: string
  /** What is at the bar's right end. */
  children?: ReactNode
}

/** The bar over a pushed page: back, its title, and what it offers. */
export function PageHeader({ title, detail, children }: PageHeaderProps) {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const { top } = useSafeAreaInsets()
  return (
    <View style={{ paddingTop: top }}>
      <View style={styles.bar}>
        <IconButton icon="back" label="Back" onPress={() => navigation.goBack()} />
        <View style={styles.titles}>
          <Text size="heading" numberOfLines={1} accessibilityRole="header">
            {title}
          </Text>
          {detail !== undefined && (
            <Text size="meta" tone="fgSubtle" mono numberOfLines={1}>
              {detail}
            </Text>
          )}
        </View>
        {children}
      </View>
    </View>
  )
}

const useStyles = makeStyles(() => ({
  bar: { minHeight: 52, flexDirection: 'row', alignItems: 'center', gap: 2, paddingHorizontal: space.xs },
  titles: { flex: 1, minWidth: 0 }
}))
