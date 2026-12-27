import { type ReactNode, use, useState } from 'react'
import { ScrollView, useWindowDimensions, View, type ViewStyle } from 'react-native'
import { useKeyboardState } from 'react-native-keyboard-controller'
import Animated, { Easing, FadeInDown, FadeOutDown } from 'react-native-reanimated'
import type {
  PromptAnswer,
  SessionPrompt
} from '../../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Button } from '../../components/Button'
import { Icon } from '../../components/Icon'
import { StateDot } from '../../components/Marks'
import { Text } from '../../components/Text'
import { control, makeStyles, motion, radius, space, useReducedMotion } from '../../theme'
import { headingOf } from '../prompt'
import type { PromptState } from '../../../../core/src/chat/answering'
import { Counts, Diff, Files } from './DiffView'
import { pathOf, totalOf, within } from '../../../../core/src/chat/diff'
import { FolderContext } from './folder'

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
        <View style={styles.lead}>
          <StateDot session={{ state: 'waiting' }} />
        </View>
        <Text size="button" accessibilityRole="header" style={styles.heading}>
          {headingOf(prompt, agent)}
        </Text>
      </View>
      <Asked prompt={prompt} folded={folded} />
      {!folded && prompt.description !== undefined && prompt.description !== '' && (
        <Text size="small" tone="fgMuted" numberOfLines={4} style={styles.under}>
          {prompt.description}
        </Text>
      )}
      {!folded && inTerminal && (
        <Text size="small" tone="fgMuted" style={styles.under}>
          Answer this one in the terminal.
        </Text>
      )}
      {reason !== null && (
        <Text size="small" tone={standing === 'refused' ? 'danger' : 'warn'} accessibilityLiveRegion="polite" style={styles.under}>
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
              <Button wide label="Deny" disabled={rests} onPress={() => onAnswer('deny')} />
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
  const folder = use(FolderContext)
  if (action === 'edit') {
    const [only] = edits
    const one = edits.length === 1 && only ? only : null
    const total = totalOf(edits)
    return (
      <>
        <View style={styles.file}>
          <Text mono={edits.length < 2} numberOfLines={3} ellipsizeMode="head" style={[styles.path, styles.machine]}>
            {one ? pathOf(one, folder) : edits.length > 1 ? `${edits.length} files` : within(text, folder)}
          </Text>
          {edits.length > 0 && <Counts added={total.added} removed={total.removed} />}
        </View>
        {!folded && edits.length > 0 && (
          <Well highest={Math.min(height * 0.26, 180)} style={styles.change}>{one ? <Diff edit={one} /> : <Files edits={edits} />}</Well>
        )}
      </>
    )
  }
  if (text === '') return null
  if (action === 'other' && answers.length === 0) return <Text size="secondary" numberOfLines={6} style={styles.under}>{text}</Text>
  return (
    <Well highest={100} style={styles.under}>
      <Text mono tone="fgMuted" selectable style={styles.machine}>
        {text}
      </Text>
    </Well>
  )
}

interface WellProps {
  /** How high it gets before what is in it scrolls. */
  highest: number
  style: ViewStyle
  children: ReactNode
}

/** Where the heading's words begin, from the edge of the buttons. */
const UNDER = space.xs + control.lead + control.leadGap

/** What is allowed or denied. While its end is out of sight it says so, so that nobody allows the start alone. */
function Well({ highest, style, children }: WellProps) {
  const styles = useStyles()
  const [height, setHeight] = useState(0)
  const [content, setContent] = useState(0)
  const [offset, setOffset] = useState(0)
  const more = height > 0 && content - height - offset > space.sm + 1
  return (
    <View style={style}>
      <ScrollView
        nestedScrollEnabled
        persistentScrollbar
        style={{ maxHeight: highest }}
        onLayout={({ nativeEvent }) => setHeight(nativeEvent.layout.height)}
        onContentSizeChange={(_width, high) => setContent(high)}
        onScroll={({ nativeEvent }) => setOffset(nativeEvent.contentOffset.y)}
        scrollEventThrottle={32}
      >
        {children}
      </ScrollView>
      {more && (
        <View pointerEvents="none" style={styles.more}>
          <Icon name="down" size={14} />
        </View>
      )}
    </View>
  )
}

const useStyles = makeStyles(({ colors, fills }) => ({
  card: {
    gap: 7,
    paddingTop: space.xs
  },
  head: { flexDirection: 'row', alignItems: 'center', gap: control.leadGap, paddingHorizontal: space.xs },
  lead: { width: control.lead, alignItems: 'center' },
  heading: { flex: 1, minWidth: 0 },
  // Under the heading's words, and as far from the sheet's edge as text is.
  under: { marginLeft: UNDER, marginRight: space.xs },
  file: { marginLeft: UNDER, marginRight: space.xs, flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', columnGap: space.sm },
  path: { flexShrink: 1, minWidth: 0 },
  machine: { fontSize: 13, lineHeight: 20, letterSpacing: -0.26 },
  change: { overflow: 'hidden', borderRadius: radius.island, backgroundColor: fills.sunken },
  more: {
    position: 'absolute',
    right: space.sm,
    bottom: 6,
    width: 24,
    height: 24,
    alignItems: 'center',
    justifyContent: 'center',
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: 12,
    backgroundColor: colors.surfaceRaised
  },
  buttons: { flexDirection: 'row', gap: space.sm, paddingTop: 7 },
  stacked: { flexDirection: 'column' }
}))
