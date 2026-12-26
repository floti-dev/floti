import { useEffect } from 'react'
import { AppState, Platform, Pressable } from 'react-native'
import { Icon } from '../components/Icon'
import { Row } from '../components/Island'
import { Text } from '../components/Text'
import { Toggle } from '../components/Toggle'
import { useHosts, useStore } from '../hosts'
import { notifying } from '../native/notifying'
import { useAppNavigation } from '../navigation/types'
import type { HostRuntime } from '../runtime/types'
import { control, makeStyles, space, TOUCH } from '../theme'
import { LEVEL_NAMES } from './levels'
import { useHostLevels } from './useHostLevels'
import { missingFrom } from './notifying'

/** The switch for notifications, with a line under it when something stands in their way, and what each computer tells while it is on. */
export function Notifications() {
  const styles = useStyles()
  const state = useStore(notifying.state)
  const hosts = useStore(useHosts().hosts)
  useEffect(() => {
    notifying.look()
    // Back from the system's own page or dialog.
    const listening = AppState.addEventListener('change', () => notifying.look())
    return () => listening.remove()
  }, [])
  const missing = missingFrom(state, Platform.OS)
  // It can still be turned off where it cannot be turned on.
  const stuck = !state.on && missing !== null
  return (
    <>
      <Toggle
        label="Notifications"
        mark={<Icon name="bell" size={18} tone={stuck ? 'off' : 'fgMuted'} />}
        on={state.on} disabled={stuck} onChange={(next) => void notifying.turn(next)} />
      {missing !== null && (
        <Pressable
          accessibilityRole={missing.press === null ? 'text' : 'button'}
          disabled={missing.press === null}
          onPress={() => notifying.putRight()}
          style={styles.missing}
        >
          <Text size="small" tone={missing.press === null ? 'fgMuted' : 'warn'}>
            {missing.says}
            {missing.press !== null && <Text size="small" tone="accentText">{` ${missing.press}`}</Text>}
          </Text>
        </Pressable>
      )}
      {state.on && hosts.map((host) => <Levels key={host.id} host={host} />)}
    </>
  )
}

/** What one computer tells by default, which a tap changes. Nothing for one that is away or has no levels. */
function Levels({ host }: { host: HostRuntime }) {
  const navigation = useAppNavigation()
  const { name } = useStore(host.host)
  const online = useStore(host.state).state === 'online'
  const levels = useHostLevels(host)
  if (!online || !levels) return null
  return (
    <Row
      title={`Sessions on ${name}`}
      inner
      chooses
      value={LEVEL_NAMES[levels.level]}
      onPress={() => navigation.navigate('HostLevels', { hostId: host.id })}
    />
  )
}

const useStyles = makeStyles(() => ({
  // It begins under the switch's name.
  missing: {
    minHeight: TOUCH,
    justifyContent: 'center',
    paddingLeft: space.xl + control.lead + control.leadGap,
    paddingRight: space.xl
  }
}))
