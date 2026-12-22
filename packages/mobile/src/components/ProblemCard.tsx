import type { ReactNode } from 'react'
import { View } from 'react-native'
import { explain } from '../hosts/problems'
import type { Host, HostProblem } from '../runtime/types'
import { makeStyles, radius, space } from '../theme'
import { Button } from './Button'
import { CopyBlock } from './CopyBlock'
import { Icon } from './Icon'
import { Text } from './Text'
import { useAppNavigation } from '../navigation/types'

interface ProblemCardProps {
  problem: HostProblem
  host: Host
  /** False where Floti does not try again by itself. */
  retries?: boolean
  children?: ReactNode
}

/** What is wrong with a host's connection and what to do about it. `children` are the actions. */
export function ProblemCard({ problem, host, retries, children }: ProblemCardProps) {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const { title, todo, command, details, needsKey } = explain(problem, host, retries)
  return (
    <View style={styles.card} accessibilityLiveRegion="polite">
      <View style={styles.head}>
        <Icon name="offline" tone="warn" />
        <View style={styles.text}>
          <Text size="strong">{title}</Text>
          <Text size="secondary" tone="fgMuted">
            {todo}
          </Text>
        </View>
      </View>
      {command !== undefined && <CopyBlock text={command} what="Command" />}
      {details?.map(({ label, value }) => (
        <View key={label}>
          <Text size="small" tone="fgSubtle">
            {label}
          </Text>
          <Text size="meta" tone="fgMuted" mono selectable>
            {value}
          </Text>
        </View>
      ))}
      <View style={styles.actions}>
        {children}
        {needsKey && <Button small icon="key" label="Show the key" onPress={() => navigation.navigate('Key')} />}
      </View>
    </View>
  )
}

/** Something the page is about to say once, over what it is about. */
export function Notice({ title, children }: { title: string; children: ReactNode }) {
  const styles = useStyles()
  return (
    <View style={styles.card} accessibilityLiveRegion="polite">
      <View style={styles.head}>
        <Icon name="offline" tone="warn" />
        <View style={styles.text}>
          <Text size="strong">{title}</Text>
          <Text size="small" tone="fgMuted">
            {children}
          </Text>
        </View>
      </View>
    </View>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  card: {
    gap: space.md,
    paddingHorizontal: space.lg,
    paddingVertical: 14,
    backgroundColor: colors.surfaceRaised,
    borderWidth: 1,
    borderColor: colors.borderStrong,
    borderRadius: radius.island
  },
  head: { flexDirection: 'row', gap: space.md },
  text: { flex: 1, minWidth: 0, gap: 3 },
  actions: { flexDirection: 'row', flexWrap: 'wrap', gap: 10 }
}))
