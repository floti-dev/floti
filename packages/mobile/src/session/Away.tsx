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
  /** What is under it: the conversation, or the screen. */
  what: string
  /** When that was last so, epoch ms, or null when nothing of it is here. */
  asOf: number | null
  onRetry: () => void
}

/** Over what is shown of a host that is away: from when it is, and what happens now. */
export function Away({ host, state, what, asOf, onRetry }: AwayProps) {
  const styles = useStyles()
  const stuck = state.state === 'offline' && !state.retries
  const known = state.state === 'offline' ? explain(state.problem, host) : null
  const title = stuck && known ? known.title : `${asOf === null ? 'Connecting' : 'Reconnecting'} to ${host.name}…`
  const from = asOf === null ? `The ${what} shows once it is connected.` : `The ${what} below is from ${clockTime(asOf, Date.now())}.`
  return (
    <View style={styles.banner} accessibilityLiveRegion="polite">
      <View style={styles.text}>
        <Text size="secondary">{title}</Text>
        <Text size="meta" tone="fgMuted">
          {[from, stuck ? known?.todo : null].filter(Boolean).join(' ')}
        </Text>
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
