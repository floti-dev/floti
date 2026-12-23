import { useEffect, useState } from 'react'
import { View } from 'react-native'
import { useStore } from '../hosts'
import { Retrying } from '../hosts/retrying'
import type { HostState } from '../runtime/types'
import { clock } from '../session/clock'
import { makeStyles, space } from '../theme'
import { Button } from './Button'
import { Spinner } from './Spinner'
import { Text } from './Text'

/** Whether a host is being tried, as it is shown, and the user's own try. */
export function useRetrying(state: HostState, onRetry: () => void): { trying: boolean; retry: () => void } {
  const [retrying] = useState(() => new Retrying(state, clock))
  const shown = useStore(retrying.trying)
  useEffect(() => retrying.follow(state), [retrying, state])
  useEffect(() => () => retrying.stop(), [retrying])
  const retry = () => {
    retrying.pressed()
    onRetry()
  }
  return { trying: shown || state.state !== 'offline', retry }
}

/** Tries a host now, or says that it is being tried. */
export function TryAgain({ state, onPress }: { state: HostState; onPress: () => void }) {
  const styles = useStyles()
  const { trying, retry } = useRetrying(state, onPress)
  if (!trying) return <Button small label="Try again" onPress={retry} />
  return (
    <View style={styles.trying}>
      <Spinner size={16} />
      <Text size="secondary" tone="fgMuted">
        Reconnecting…
      </Text>
    </View>
  )
}

const useStyles = makeStyles(() => ({
  // As high as the button it stands in for.
  trying: { minHeight: 40, flexDirection: 'row', alignItems: 'center', gap: space.sm }
}))
