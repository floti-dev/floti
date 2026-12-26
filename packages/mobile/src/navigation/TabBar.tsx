import type { BottomTabBarProps } from '@react-navigation/bottom-tabs'
import { Pressable, View } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { Icon, type IconName } from '../components/Icon'
import { StateDot } from '../components/Marks'
import { Text } from '../components/Text'
import { useHostsNow } from '../hosts'
import { isLive } from '../hosts/home'
import { NewSessionButton } from '../screens/NewSessionButton'
import { control, makeStyles, radius, space } from '../theme'
import type { TabParams } from './types'

const ICONS: Record<keyof TabParams, IconName> = { Sessions: 'terminal', Plugins: 'plug', Settings: 'gear' }

/** The sheet at the foot of the three tabs: the tabs, and at its right what the sessions' one does. */
export function TabBar({ state, navigation }: BottomTabBarProps) {
  const styles = useStyles()
  const { bottom } = useSafeAreaInsets()
  // Of a host that has not said, nobody knows.
  const waiting = useHostsNow()
    .filter(isLive)
    .flatMap(({ sessions }) => sessions.list.filter(({ state }) => state === 'waiting')).length
  return (
    <View style={[styles.bar, { paddingBottom: space.sm + bottom }]}>
      <View accessibilityRole="tablist" style={styles.tabs}>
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
              {({ pressed }) => {
                const fill = chosen ? (pressed ? 'chosenPressed' : 'chosen') : pressed ? 'pressed' : 'none'
                const tone = chosen ? 'fg' : 'fgMuted'
                return (
                  <>
                    {/* A view of its own for each fill: Android drops the corners of a ground that changes. */}
                    <View key={fill} style={[styles.fill, styles[fill]]} />
                    <View>
                      <Icon name={ICONS[name]} tone={tone} />
                      {needsYou && (
                        <View style={styles.dot}>
                          <StateDot session={{ state: 'waiting' }} />
                        </View>
                      )}
                    </View>
                    {/* Larger, a name no longer fits its tab beside New session. */}
                    <Text size="tab" tone={tone} numberOfLines={1} maxFontSizeMultiplier={1.2}>
                      {name}
                    </Text>
                  </>
                )
              }}
            </Pressable>
          )
        })}
      </View>
      {state.routes[state.index]?.name === 'Sessions' && <NewSessionButton />}
    </View>
  )
}

const useStyles = makeStyles(({ colors, fills }) => ({
  bar: {
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'space-between',
    gap: space.sm,
    paddingTop: space.sm,
    paddingLeft: 10,
    paddingRight: space.lg,
    borderTopLeftRadius: radius.sheet,
    borderTopRightRadius: radius.sheet,
    backgroundColor: colors.surface
  },
  tabs: { flex: 1, flexDirection: 'row' },
  tab: {
    flex: 1,
    maxWidth: control.tab.width,
    minHeight: control.tab.height,
    alignItems: 'center',
    justifyContent: 'center',
    gap: 3
  },
  fill: { position: 'absolute', top: 1, right: 0, bottom: 1, left: 0, borderRadius: radius.well },
  none: {},
  pressed: { backgroundColor: fills.plain },
  chosen: { backgroundColor: fills.chosen },
  chosenPressed: { backgroundColor: fills.chosenPressed },
  dot: { position: 'absolute', top: -4, right: -15 }
}))
