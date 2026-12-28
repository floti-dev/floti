import type { ReactNode } from 'react'
import { View } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { control, makeStyles } from '../theme'
import { Facts } from './Facts'
import { IconButton } from './IconButton'
import { Text } from './Text'
import { useAppNavigation } from '../navigation/types'

interface PageHeaderProps {
  title: string
  /** A line under the title: such as where the page's subject is, or a node that draws itself. */
  detail?: ReactNode
  /** In its place, what is known of the page, a fact each. */
  facts?: readonly (string | null | undefined)[] | null | undefined
  /** What is at the bar's right end. */
  children?: ReactNode
}

/** The bar over a pushed page: back, its title, and what it offers. */
export function PageHeader({ title, detail, facts, children }: PageHeaderProps) {
  const styles = useStyles()
  const navigation = useAppNavigation()
  // It has something at its sides only on a phone that lies on its own.
  const { top, left, right } = useSafeAreaInsets()
  return (
    <View style={{ paddingTop: top, paddingLeft: left, paddingRight: right }}>
      <View style={styles.bar}>
        <IconButton icon="back" label="Back" onPress={() => navigation.goBack()} />
        <View style={styles.titles}>
          <Text size="heading" numberOfLines={1} accessibilityRole="header">
            {title}
          </Text>
          {facts ? (
            <Facts facts={facts} />
          ) : typeof detail === 'string' ? (
            <Text size="meta" tone="fgMuted" numberOfLines={1}>
              {detail}
            </Text>
          ) : (
            detail
          )}
        </View>
        {children}
      </View>
    </View>
  )
}

const useStyles = makeStyles(() => ({
  // Back is as wide as brings the title to where a row's name begins.
  bar: { minHeight: control.header, flexDirection: 'row', alignItems: 'center', paddingLeft: 2, paddingRight: 6 },
  titles: { flex: 1, minWidth: 0, paddingLeft: 2 }
}))
