import { useEffect } from 'react'
import { AppState, Pressable } from 'react-native'
import { Text } from '../components/Text'
import { Toggle } from '../components/Toggle'
import { useStore } from '../hosts'
import { notifying } from '../native/notifying'
import { makeStyles, space, TOUCH } from '../theme'
import { missingFrom } from './notifying'

/** The switch for notifications, with a line under it when something stands in their way. */
export function Notifications() {
  const styles = useStyles()
  const state = useStore(notifying.state)
  useEffect(() => {
    notifying.look()
    // Back from the system's own page or dialog.
    const listening = AppState.addEventListener('change', () => notifying.look())
    return () => listening.remove()
  }, [])
  const missing = missingFrom(state)
  // It can still be turned off where it cannot be turned on.
  const stuck = !state.on && missing !== null
  return (
    <>
      <Toggle label="Notifications" on={state.on} disabled={stuck} onChange={(next) => void notifying.turn(next)} />
      {missing !== null && (
        <Pressable
          accessibilityRole={missing.press === null ? 'text' : 'button'}
          disabled={missing.press === null}
          onPress={() => notifying.putRight()}
          style={styles.missing}
        >
          <Text size="meta" tone={missing.press === null ? 'fgSubtle' : 'warn'}>
            {missing.says}
            {missing.press !== null && <Text size="meta" tone="accentText">{` ${missing.press}`}</Text>}
          </Text>
        </Pressable>
      )}
    </>
  )
}

const useStyles = makeStyles(() => ({
  missing: { minHeight: TOUCH, justifyContent: 'center', paddingHorizontal: space.lg }
}))
