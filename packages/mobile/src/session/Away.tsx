import { View } from 'react-native'
import { Button } from '../components/Button'
import { Text } from '../components/Text'
import { clockTime } from '../hosts/home'
import { explain } from '../hosts/problems'
import type { Host, HostState } from '../runtime/types'
import { makeStyles, space } from '../theme'

interface AwayProps {
  host: Host
  state: Exclude<HostState, { state: 'online' }>
  /** When what is under it was last so, epoch ms, or null when nothing of it is here. */
  asOf: number | null
  onRetry: () => void
}

/** Over what is shown of a host that is away: from when it is, and what happens now. */
export function Away({ host, state, asOf, onRetry }: AwayProps) {
  const styles = useStyles()
  // Nothing is on its way without a network, or until the user has done something.
  const stands = state.state === 'offline' && (!state.retries || state.problem.kind === 'noNetwork')
  const title = stands ? explain(state.problem, host).title : `Reconnecting to ${host.name}…`
  return (
    <View style={styles.banner} accessibilityLiveRegion="polite">
      <View style={styles.text}>
        <Text size="secondary">{title}</Text>
        {asOf !== null && (
          <Text size="meta" tone="fgMuted">
            {`Last updated ${clockTime(asOf, Date.now())}.`}
          </Text>
        )}
      </View>
      <Button small label="Try again" onPress={onRetry} />
    </View>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  banner: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: space.md,
    paddingVertical: space.md,
    paddingLeft: space.lg,
    paddingRight: space.md,
    backgroundColor: colors.surfaceRaised,
    borderBottomWidth: 1,
    borderBottomColor: colors.borderStrong
  },
  text: { flex: 1, minWidth: 0, gap: 2 }
}))
