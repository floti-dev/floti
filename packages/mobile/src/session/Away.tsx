import { View } from 'react-native'
import { Button } from '../components/Button'
import { ScanCode } from '../components/ScanCode'
import { Spinner } from '../components/Spinner'
import { Text } from '../components/Text'
import { useRetrying } from '../components/TryAgain'
import { clockTime } from '../hosts/home'
import { explain } from '../hosts/problems'
import { needsNewCode } from '../runtime/retries'
import type { Host, HostState } from '../runtime/types'
import { makeStyles, space } from '../theme'

interface AwayProps {
  host: Host
  state: Exclude<HostState, { state: 'online' }>
  /** When what is under it was last so, epoch ms, or null when nothing of it is here. */
  asOf: number | null
  /** What is under it instead, where it is not of a time. */
  note?: string | null
  onRetry: () => void
}

/** Over what is shown of a host that is away: from when it is, and that it is being tried, or why not with Try again. */
export function Away({ host, state, asOf, note = null, onRetry }: AwayProps) {
  const styles = useStyles()
  const { trying, retry } = useRetrying(state, onRetry)
  const title = (trying && !(state.state === 'offline' && needsNewCode(state.problem))) || state.state !== 'offline' ? `Reconnecting to ${host.name}…` : explain(state.problem, host).title
  return (
    <View style={styles.banner} accessibilityLiveRegion="polite">
      <View style={styles.text}>
        <Text size="secondary">{title}</Text>
        {(note !== null || asOf !== null) && (
          <Text size="meta" tone="fgMuted">
            {note ?? (asOf !== null && `Last updated ${clockTime(asOf, Date.now())}.`)}
          </Text>
        )}
      </View>
      {state.state === 'offline' && needsNewCode(state.problem) ? (
        <ScanCode />
      ) : trying ? (
        <View style={styles.mark}>
          <Spinner />
        </View>
      ) : (
        <Button small label="Try again" onPress={retry} />
      )}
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
  text: { flex: 1, minWidth: 0, gap: 2 },
  // As high as the button, so that nothing under the banner moves.
  mark: { minHeight: 40, justifyContent: 'center', paddingRight: space.xs }
}))
