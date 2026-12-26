import type { BottomTabBarProps } from '@react-navigation/bottom-tabs'
import { Pressable, useWindowDimensions, View } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { Fade } from '../components/Fade'
import { floating, FOOT_FADE, tabFoot, underBar } from '../components/foot'
import { Icon, type IconName } from '../components/Icon'
import { StateDot } from '../components/Marks'
import { WIDEST } from '../components/Page'
import { Text } from '../components/Text'
import { useHostsNow } from '../hosts'
import { isLive } from '../hosts/home'
import { NewSessionButton } from '../screens/NewSessionButton'
import { control, makeStyles, radius, space, type } from '../theme'
import type { TabParams } from './types'

/** How much larger the phone's text size makes a tab's name: past it, it no longer fits its tab on a narrow phone. */
const LARGEST = 1.4

const ICONS: Record<keyof TabParams, IconName> = { Sessions: 'terminal', Plugins: 'plug', Settings: 'gear' }

/** At the foot of the three tabs, over their lists: a bar with the tabs, and New session beside it. */
export function TabBar({ state, navigation }: BottomTabBarProps) {
  const styles = useStyles()
  const { bottom } = useSafeAreaInsets()
  // Scaled here, as Android holds only the letters to a `maxFontSizeMultiplier`, and not their line.
  const scale = Math.min(useWindowDimensions().fontScale, LARGEST)
  const label = { fontSize: type.tab.fontSize * scale, lineHeight: type.tab.lineHeight * scale }
  // Of a host that has not said, nobody knows.
  const waiting = useHostsNow()
    .filter(isLive)
    .flatMap(({ sessions }) => sessions.list.filter(({ state }) => state === 'waiting')).length
  return (
    <View style={styles.foot} pointerEvents="box-none">
      <Fade toward="down" height={tabFoot(bottom)} over={FOOT_FADE.over} />
      {/* It takes the touches beside the bar too, where a row behind can no longer be seen. */}
      <View style={[styles.row, { paddingBottom: underBar(bottom) }]}>
        <View accessibilityRole="tablist" style={styles.bar}>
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
                      <Text size="tab" tone={tone} numberOfLines={1} allowFontScaling={false} style={label}>
                        {name}
                      </Text>
                    </>
                  )
                }}
              </Pressable>
            )
          })}
        </View>
        <NewSessionButton />
      </View>
    </View>
  )
}

const useStyles = makeStyles((theme) => ({
  // Over the pages, which would otherwise end where it begins.
  foot: { position: 'absolute', right: 0, bottom: 0, left: 0, paddingTop: FOOT_FADE.above },
  row: { width: '100%', maxWidth: WIDEST, alignSelf: 'center', flexDirection: 'row', gap: 10, paddingHorizontal: space.lg },
  bar: {
    ...floating(theme),
    flex: 1,
    height: control.bar,
    flexDirection: 'row',
    // Its line is part of the inset.
    padding: control.barInset - 1,
    borderRadius: radius.sheet
  },
  tab: { flex: 1, alignItems: 'center', justifyContent: 'center', gap: 3 },
  fill: { position: 'absolute', top: 0, right: 0, bottom: 0, left: 0, borderRadius: radius.field },
  none: {},
  pressed: { backgroundColor: theme.fills.plain },
  chosen: { backgroundColor: theme.fills.chosen },
  chosenPressed: { backgroundColor: theme.fills.chosenPressed },
  dot: { position: 'absolute', top: -4, right: -13 }
}))
