import { useEffect } from 'react'
import { AppState, Pressable } from 'react-native'
import { Text } from '../components/Text'
import { Toggle } from '../components/Toggle'
import { useStore } from '../hosts'
import { notifying } from '../native/notifying'
import { makeStyles, space, TOUCH } from '../theme'

/** The switch for notifications, with a line under it when the system stands in their way. */
export function Notifications() {
  const styles = useStyles()
  const { on, notifications, unrestricted } = useStore(notifying.allowed)
  useEffect(() => {
    notifying.look()
    // Back from the system's own page or dialog.
    const listening = AppState.addEventListener('change', () => notifying.look())
    return () => listening.remove()
  }, [])
  const missing = !on ? null : !notifications ? 'Blocked in Android settings.' : !unrestricted ? 'May be late while the phone sleeps.' : null
  return (
    <>
      <Toggle label="Notifications" on={on} onChange={(next) => void notifying.turn(next)} />
      {missing !== null && (
        <Pressable accessibilityRole="button" onPress={() => notifying.putRight()} style={styles.missing}>
          <Text size="meta" tone="warn">
            {missing}{' '}
            <Text size="meta" tone="accentText">
              {notifications ? 'Allow in background' : 'Open settings'}
            </Text>
          </Text>
        </Pressable>
      )}
    </>
  )
}

const useStyles = makeStyles(() => ({
  missing: { minHeight: TOUCH, justifyContent: 'center', paddingHorizontal: space.lg }
}))
