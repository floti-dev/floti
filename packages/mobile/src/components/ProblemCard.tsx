import type { ReactNode } from 'react'
import { View } from 'react-native'
import { explain } from '../hosts/problems'
import type { Host, HostProblem } from '../runtime/types'
import { control, makeStyles, space } from '../theme'
import { Button } from './Button'
import { CopyBlock } from './CopyBlock'
import { Details } from './Details'
import { Key } from './HostFacts'
import { Icon } from './Icon'
import { StateDot } from './Marks'
import { ScanCode } from './ScanCode'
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
  const { title, todo, command, keys, reason, needsKey, offersCode } = explain(problem, host, retries)
  return (
    <View style={styles.card} accessibilityLiveRegion="polite">
      <View style={styles.head}>
        <View style={styles.lead}>
          {retries === false ? <StateDot session={{ state: 'error' }} size={18} /> : <Icon name="offline" tone="warn" />}
        </View>
        <View style={styles.text}>
          <Text size="strong">{title}</Text>
          {todo !== undefined && (
            <Text size="secondary" tone="fgMuted">
              {todo}
            </Text>
          )}
        </View>
      </View>
      {command !== undefined && <CopyBlock text={command} what="Command" />}
      {keys?.map(({ label, value }) => (
        <Key key={label} label={label} value={value} />
      ))}
      <View style={styles.actions}>
        {children}
        {needsKey && <Button small icon="key" label="Show key" onPress={() => navigation.navigate('Key')} />}
        {offersCode && retries !== false && <ScanCode />}
        {reason !== undefined && <Details>{reason}</Details>}
      </View>
    </View>
  )
}

/** Something the page is about to say once, over what it is about. */
export function Notice({ title, children }: { title: string; children?: ReactNode }) {
  const styles = useStyles()
  return (
    <View style={styles.card} accessibilityLiveRegion="polite">
      <View style={styles.head}>
        <View style={styles.lead}>
          <Icon name="offline" tone="warn" />
        </View>
        <View style={styles.text}>
          <Text size="strong">{title}</Text>
          {children !== undefined && (
            <Text size="small" tone="fgMuted">
              {children}
            </Text>
          )}
        </View>
      </View>
    </View>
  )
}

const useStyles = makeStyles(() => ({
  card: { gap: space.md },
  head: { flexDirection: 'row', gap: control.leadGap },
  lead: { width: control.lead, alignItems: 'center', paddingTop: 1 },
  text: { flex: 1, minWidth: 0, gap: 3 },
  actions: { flexDirection: 'row', flexWrap: 'wrap', gap: 10 }
}))
