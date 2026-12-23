import type { ReactNode } from 'react'
import { View } from 'react-native'
import { makeStyles, space } from '../theme'
import { Text } from './Text'

interface EmptyProps {
  title: string
  children?: string
  detail?: string | undefined
  action?: ReactNode
}

/** In place of what a page would show, saying why there is none. */
export function Empty({ title, children, detail, action }: EmptyProps) {
  const styles = useStyles()
  return (
    <View style={styles.empty}>
      <Text size="strong" style={styles.centered}>
        {title}
      </Text>
      {children !== undefined && (
        <Text size="secondary" tone="fgMuted" style={styles.centered}>
          {children}
        </Text>
      )}
      {detail !== undefined && (
        <Text size="meta" tone="fgSubtle" mono style={styles.centered}>
          {detail}
        </Text>
      )}
      {action !== undefined && <View style={styles.action}>{action}</View>}
    </View>
  )
}

const useStyles = makeStyles(() => ({
  empty: { flex: 1, alignItems: 'center', gap: space.md, paddingTop: 56, paddingHorizontal: space.xxl },
  action: { alignItems: 'center' },
  centered: { textAlign: 'center', maxWidth: 420 }
}))
