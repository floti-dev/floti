import type { ReactNode } from 'react'
import { type RefreshControlProps, ScrollView, View } from 'react-native'
import { KeyboardAwareScrollView, KeyboardStickyView } from 'react-native-keyboard-controller'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { makeStyles, space, TOUCH } from '../theme'
import { Text } from './Text'

/** The widest a page's content goes, on a tablet or a phone on its side. */
const WIDEST = 640

interface TabPageProps {
  title: string
  children: ReactNode
  refreshControl?: React.ReactElement<RefreshControlProps>
  /** The tab's one action, which stays at its foot over what scrolls. */
  action?: ReactNode
}

/** A tab: its large title, and its groups under it. */
export function TabPage({ title, children, refreshControl, action }: TabPageProps) {
  const styles = useStyles()
  const insets = useSafeAreaInsets()
  return (
    <View style={styles.fill}>
      <ScrollView
        refreshControl={refreshControl}
        contentContainerStyle={[
          styles.tab,
          { paddingTop: insets.top + space.md, paddingBottom: action ? TOUCH + 2 * space.xxl : space.xxl }
        ]}
      >
        <Text size="large" accessibilityRole="header" style={styles.large}>
          {title}
        </Text>
        <View style={styles.groups}>{children}</View>
      </ScrollView>
      {action && <View style={styles.action}>{action}</View>}
    </View>
  )
}

/**
 * What is under a pushed page's header: `children`, which scroll clear of the
 * keyboard, and `foot`, the page's action, which stays over it.
 */
export function PageBody({ children, foot, centered }: { children: ReactNode; foot?: ReactNode; centered?: boolean }) {
  const styles = useStyles()
  const { bottom } = useSafeAreaInsets()
  const end = Math.max(space.lg, bottom + space.sm)
  return (
    <>
      <KeyboardAwareScrollView
        keyboardShouldPersistTaps="handled"
        bottomOffset={foot ? 96 : space.xl}
        style={styles.fill}
        contentContainerStyle={[styles.body, centered && styles.centered, { paddingBottom: foot ? space.xxl : end }]}
      >
        {children}
      </KeyboardAwareScrollView>
      {foot && (
        <KeyboardStickyView offset={{ opened: end - space.md }}>
          <View style={[styles.foot, { paddingBottom: end }]}>{foot}</View>
        </KeyboardStickyView>
      )}
    </>
  )
}

const useStyles = makeStyles(({ colors }) => {
  const column = { width: '100%', maxWidth: WIDEST, alignSelf: 'center' } as const
  return {
    fill: { flex: 1 },
    tab: column,
    action: { position: 'absolute', right: space.lg, bottom: space.lg },
    large: { paddingHorizontal: space.xl, paddingBottom: 18 },
    groups: { paddingHorizontal: space.lg, gap: 22 },
    body: { ...column, paddingHorizontal: space.lg, paddingTop: space.md, gap: 22 },
    centered: { flexGrow: 1, justifyContent: 'center' },
    foot: { ...column, gap: 10, paddingHorizontal: space.lg, paddingTop: space.md, backgroundColor: colors.bg }
  }
})
