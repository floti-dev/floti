import { ScrollView, useWindowDimensions, View } from 'react-native'
import { useKeyboardState } from 'react-native-keyboard-controller'
import Animated, { Easing, FadeInDown, FadeOutDown } from 'react-native-reanimated'
import type {
  PromptAnswer,
  SessionPrompt
} from '../../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Button } from '../../components/Button'
import { Icon } from '../../components/Icon'
import { Text } from '../../components/Text'
import { makeStyles, motion, radius, space, useReducedMotion } from '../../theme'
import { headingOf } from '../prompt'
import type { PromptState } from './answering'
import { Counts, Diff, Files } from './DiffView'
import { pathOf, totalOf } from './diff'

const ENTERING = FadeInDown.duration(motion.quick)
  .easing(Easing.bezier(...motion.curve))
  .withInitialValues({ opacity: 0, transform: [{ translateY: 16 }] })

interface PromptCardProps {
  prompt: SessionPrompt
  /** What the session's program is called. */
  agent: string
  state: PromptState
  /** Whether the host is there to be answered. */
  live: boolean
  onAnswer: (answer: PromptAnswer) => void
  onTerminal: () => void
}

/** What the agent asks to do, and its answers. With the keyboard up only what fits over it is there. */
export function PromptCard({ prompt, agent, state: { standing, reason }, live, onAnswer, onTerminal }: PromptCardProps) {
  const styles = useStyles()
  const reduced = useReducedMotion()
  const { fontScale } = useWindowDimensions()
  const folded = useKeyboardState(({ isVisible }) => isVisible)
  const inTerminal = prompt.answers.length === 0
  const rests = !live || standing === 'asked'
  return (
    <Animated.View
      entering={reduced ? undefined : ENTERING}
      exiting={reduced ? undefined : FadeOutDown.duration(motion.quick)}
      style={styles.card}
    >
      <View style={styles.head} accessibilityLiveRegion="polite">
        <Icon name="ask" size={17} tone="warn" />
        <Text size="secondary" accessibilityRole="header" style={styles.heading}>
          {headingOf(prompt, agent)}
        </Text>
      </View>
      <Asked prompt={prompt} folded={folded} />
      {!folded && prompt.description !== undefined && prompt.description !== '' && (
        <Text size="small" tone="fgMuted" numberOfLines={4}>
          {prompt.description}
        </Text>
      )}
      {!folded && inTerminal && (
        <Text size="small" tone="fgMuted">
          The phone has no keys for this menu. Answer it in the terminal.
        </Text>
      )}
      {reason !== null && (
        <Text size="small" tone={standing === 'refused' ? 'danger' : 'warn'} accessibilityLiveRegion="polite">
          {reason}
        </Text>
      )}
      {/* Side by side while their words fit. */}
      <View style={[styles.buttons, fontScale > 1.5 && styles.stacked]}>
        {inTerminal || standing === 'refused' ? (
          <Button wide icon="terminal" kind="primary" label="Open terminal" disabled={!live} onPress={onTerminal} />
        ) : (
          <>
            {prompt.answers.includes('allowOnce') && (
              <Button wide kind="primary" label="Allow once" disabled={rests} onPress={() => onAnswer('allowOnce')} />
            )}
            {prompt.answers.includes('deny') && (
              <Button wide kind="danger" label="Deny" disabled={rests} onPress={() => onAnswer('deny')} />
            )}
          </>
        )}
      </View>
    </Animated.View>
  )
}

/** The command, the change or the question itself. */
function Asked({ prompt: { action, text, edits = [], answers }, folded }: { prompt: SessionPrompt; folded: boolean }) {
  const styles = useStyles()
  const { height } = useWindowDimensions()
  if (action === 'edit') {
    const [only] = edits
    const one = edits.length === 1 && only ? only : null
    const total = totalOf(edits)
    return (
      <>
        <View style={styles.file}>
          <Text mono={edits.length < 2} numberOfLines={3} ellipsizeMode="head" style={[styles.path, styles.machine]}>
            {one ? pathOf(one) : edits.length > 1 ? `${edits.length} files` : text}
          </Text>
          {edits.length > 0 && <Counts added={total.added} removed={total.removed} />}
        </View>
        {!folded && edits.length > 0 && (
          <ScrollView nestedScrollEnabled style={[styles.well, { maxHeight: Math.min(height * 0.26, 180) }]}>
            {one ? <Diff edit={one} /> : <Files edits={edits} />}
          </ScrollView>
        )}
      </>
    )
  }
  if (text === '') return null
  if (action === 'other' && answers.length === 0) return <Text numberOfLines={6}>{text}</Text>
  return (
    <ScrollView nestedScrollEnabled style={[styles.well, styles.command]} contentContainerStyle={styles.commandText}>
      <Text mono selectable style={styles.machine}>
        {text}
      </Text>
    </ScrollView>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  card: {
    gap: 9,
    padding: space.md,
    borderWidth: 1,
    borderColor: colors.borderStrong,
    borderRadius: radius.well,
    backgroundColor: colors.surfaceRaised
  },
  head: { flexDirection: 'row', alignItems: 'center', gap: space.sm },
  heading: { flex: 1, minWidth: 0, fontWeight: 500 },
  file: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', columnGap: space.sm },
  path: { flexShrink: 1, minWidth: 0 },
  machine: { fontSize: 12.5, lineHeight: 19 },
  well: {
    // Only as high as what is in it.
    flexGrow: 0,
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: radius.island,
    backgroundColor: colors.surfaceSunken
  },
  command: { maxHeight: 96 },
  commandText: { paddingVertical: space.sm, paddingHorizontal: 10 },
  buttons: { flexDirection: 'row', gap: space.sm },
  stacked: { flexDirection: 'column' }
}))
