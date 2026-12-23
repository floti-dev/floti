import type { BottomTabBarProps } from '@react-navigation/bottom-tabs'
import { Pressable, View } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { Icon, type IconName } from '../components/Icon'
import { Text } from '../components/Text'
import { useHostsNow } from '../hosts'
import { isLive } from '../hosts/home'
import { makeStyles, space, TOUCH, type } from '../theme'
import type { TabParams } from './types'

const ICONS: Record<keyof TabParams, IconName> = { Sessions: 'terminal', Plugins: 'plug', Settings: 'gear' }

export function TabBar({ state, navigation }: BottomTabBarProps) {
  const styles = useStyles()
  const { bottom } = useSafeAreaInsets()
  // Of a host that has not said, nobody knows.
  const waiting = useHostsNow()
    .filter(isLive)
    .flatMap(({ sessions }) => sessions.list.filter(({ state }) => state === 'waiting')).length
  return (
    <View accessibilityRole="tablist" style={[styles.bar, { paddingBottom: Math.max(space.sm, bottom) }]}>
      {state.routes.map((route, index) => {
        const name = route.name as keyof TabParams
        const chosen = index === state.index
        const needsYou = name === 'Sessions' && waiting > 0
        const press = () => {
          const event = navigation.emit({ type: 'tabPress', target: route.key, canPreventDefault: true })
          if (!chosen && !event.defaultPrevented) navigation.navigate(route.name)
        }
        return (
          <Pressable
            key={route.key}
            accessibilityRole="tab"
            accessibilityState={{ selected: chosen }}
            accessibilityLabel={needsYou ? `${name}, ${waiting} ${waiting === 1 ? 'needs' : 'need'} you` : name}
            onPress={press}
            style={styles.tab}
          >
            {/* A view of its own each time: Android drops the corners of a ground that changes. */}
            <View key={chosen ? 'chosen' : 'other'} style={[styles.pill, chosen && styles.chosen]}>
              <Icon name={ICONS[name]} tone={chosen ? 'accentText' : 'fgSubtle'} />
              {needsYou && <View style={styles.dot} />}
            </View>
            <Text size="meta" tone={chosen ? 'fg' : 'fgSubtle'} style={chosen && { fontWeight: type.strong.fontWeight }}>
              {name}
            </Text>
          </Pressable>
        )
      })}
    </View>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  bar: {
    flexDirection: 'row',
    paddingTop: space.sm,
    borderTopWidth: 1,
    borderTopColor: colors.border,
    backgroundColor: colors.bg
  },
  tab: { flex: 1, minHeight: TOUCH, alignItems: 'center', gap: space.xs },
  pill: {
    width: 56,
    height: 30,
    alignItems: 'center',
    justifyContent: 'center',
    borderRadius: 15
  },
  chosen: { backgroundColor: colors.accentSoft },
  dot: {
    position: 'absolute',
    top: 3,
    right: 14,
    width: 8,
    height: 8,
    borderRadius: 4,
    backgroundColor: colors.warn
  }
}))
