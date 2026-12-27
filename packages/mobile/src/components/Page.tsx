import type { ReactNode } from 'react'
import { type RefreshControlProps, ScrollView, View } from 'react-native'
import { KeyboardAwareScrollView, KeyboardStickyView } from 'react-native-keyboard-controller'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { makeStyles, radius, space } from '../theme'
import { tabFoot } from './foot'
import { OnSheet } from './ground'
import { FlotiMark } from './Icon'
import { Text } from './Text'

/** The widest a page's content goes, on a tablet or a phone on its side. */
export const WIDEST = 640

interface TabPageProps {
  title: string
  /** What is at the title's right. */
  action?: ReactNode
  children: ReactNode
  refreshControl?: React.ReactElement<RefreshControlProps>
}

/** A tab: its large title, and its groups under it. */
export function TabPage({ title, action, children, refreshControl }: TabPageProps) {
  const styles = useStyles()
  const insets = useSafeAreaInsets()
  return (
    // What scrolls stops under the clock, and goes on behind the tab bar.
    <View style={[styles.fill, { paddingTop: insets.top }]}>
      <ScrollView
        style={styles.fill}
        keyboardShouldPersistTaps="handled"
        keyboardDismissMode="on-drag"
        refreshControl={refreshControl}
        contentContainerStyle={[styles.tab, { paddingBottom: tabFoot(insets.bottom) }]}
      >
        <TabHead title={title} action={action} />
        <View style={styles.groups}>{children}</View>
      </ScrollView>
    </View>
  )
}

/** What a tab begins with: Floti's mark and the tab's title. */
export function TabHead({ title, action }: Pick<TabPageProps, 'title' | 'action'>) {
  const styles = useStyles()
  return (
    <View style={styles.head}>
      <FlotiMark size={24} />
      <Text size="large" accessibilityRole="header" style={styles.title}>
        {title}
      </Text>
      {action !== undefined && <View style={styles.action}>{action}</View>}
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
          <Foot>{foot}</Foot>
        </KeyboardStickyView>
      )}
    </>
  )
}

/** The sheet at the foot of a page, with what the page does. */
export function Foot({ children }: { children: ReactNode }) {
  const styles = useStyles()
  const { bottom } = useSafeAreaInsets()
  return (
    <OnSheet value={true}>
      <View style={styles.foot}>
        <View style={[styles.actions, { paddingBottom: Math.max(space.lg, bottom + space.sm) }]}>{children}</View>
      </View>
    </OnSheet>
  )
}

const useStyles = makeStyles(({ colors }) => {
  const column = { width: '100%', maxWidth: WIDEST, alignSelf: 'center' } as const
  return {
    fill: { flex: 1 },
    tab: column,
    head: { minHeight: 56, flexDirection: 'row', alignItems: 'center', gap: 10, paddingHorizontal: space.xl },
    title: { flex: 1 },
    // Its glyph is as far from the edge as the mark is, and it is wider to the touch.
    action: { marginRight: -10 },
    groups: { paddingHorizontal: space.xl, paddingTop: 14, gap: 18 },
    body: { ...column, paddingHorizontal: space.xl, paddingTop: space.md, gap: 22 },
    centered: { flexGrow: 1, justifyContent: 'center' },
    foot: { borderTopLeftRadius: radius.sheet, borderTopRightRadius: radius.sheet, backgroundColor: colors.surface },
    actions: { ...column, gap: 6, paddingHorizontal: space.lg, paddingTop: space.lg }
  }
})
