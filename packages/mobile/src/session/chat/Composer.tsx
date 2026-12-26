import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { Keyboard, Pressable, ScrollView, TextInput, type TextInputInstance, View } from 'react-native'
import { useReanimatedKeyboardAnimation } from 'react-native-keyboard-controller'
import Animated, { Easing, FadeInDown, FadeOutDown, useAnimatedStyle } from 'react-native-reanimated'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import type {
  PromptAnswer,
  SessionPrompt
} from '../../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { waitsOnLine } from '../../../../core/src/attention/waits'
import { Button } from '../../components/Button'
import { Icon } from '../../components/Icon'
import { Text } from '../../components/Text'
import { useStore } from '../../hosts'
import { useAppNavigation } from '../../navigation/types'
import { MOST_PICTURES } from '../../pictures/attachment'
import { Attached } from '../../pictures/Attached'
import { calledOf } from '../../hosts/home'
import type { HostRuntime, HostSession } from '../../runtime/types'
import { makeStyles, motion, radius, space, TOUCH, type, useReducedMotion } from '../../theme'
import { clock } from '../clock'
import { Answering, stateOf } from './answering'
import { type Command, commandIn, commandTyped, matching, readCommands } from './commands'
import type { Outbox } from './outbox'
import { PromptCard } from './PromptCard'
import { offersStop, Stop } from './stop'

interface ComposerProps {
  host: HostRuntime
  sessionId: number
  session: HostSession | null
  /** What the session's program is called. */
  agent: string
  outbox: Outbox
  /** Whether a message to the session can have pictures. */
  takesPictures: boolean
  /** Whether what the session is doing is known as it is now, and it can be written to. */
  live: boolean
  onTerminal: () => void
  /** The host gave the user's answer to a prompt. */
  onAnswered: (prompt: SessionPrompt, answer: PromptAnswer) => void
  /** Closes it, where it is over the terminal: it opens there to be typed in, and goes once something is sent. */
  onClose?: () => void
}

/** Where the user writes to the session, over the keyboard, with what the agent asks above it. */
export function Composer({ host, sessionId, session, agent, outbox, takesPictures, live, onTerminal, onAnswered, onClose }: ComposerProps) {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const { draft, pictures, trouble } = useStore(outbox.view)
  const input = useRef<TextInputInstance>(null)
  const typed = commandTyped(draft)
  // Any command, as what is sent decides whether its terminal is shown.
  const commands = useCommands(host, session, live && draft.startsWith('/'))
  const found = typed === null ? [] : matching(commands, typed)
  const canSend = live && (draft.trim() !== '' || pictures.length > 0)
  const stop = useStop(host, sessionId, session)
  const standing = useStore(stop.standing)
  const stops = offersStop(session, live, standing)
  const answering = useAnswering(host, sessionId, onAnswered)
  const lastAnswered = useStore(answering.last)
  const waiting = session?.state === 'waiting' ? session : null
  const prompt = waiting?.prompt
  const asked = prompt && stateOf(lastAnswered, prompt.id)
  const promptId = prompt?.id
  useLayoutEffect(() => {
    if (promptId !== undefined) answering.came()
  }, [answering, promptId])
  const startTyping = () => {
    // One that kept the focus as the keyboard was put away would not bring it back.
    if (!Keyboard.isVisible()) input.current?.blur()
    input.current?.focus()
  }
  const choose = (name: string) => {
    outbox.write(`/${name} `)
    startTyping()
  }
  const send = () => {
    const command = commandIn(commands, draft)
    // With pictures it is a message that names them first.
    const opens = command?.opensScreen === true && pictures.length === 0
    if (!outbox.send()) return
    if (opens) onTerminal()
    onClose?.()
  }
  return (
    <View style={styles.composer}>
      <View style={styles.column}>
        {!onClose && live && waiting && !prompt && <Asks waitsOn={waiting.detail} onTerminal={onTerminal} />}
        {!onClose && prompt && asked && asked.standing !== 'answered' && (
          // Each its own: a finger on one is not on the next.
          <PromptCard
            key={prompt.id}
            prompt={prompt}
            agent={agent}
            state={asked}
            live={live}
            onAnswer={(answer) => answering.give(prompt, answer)}
            onTerminal={onTerminal}
          />
        )}
        {found.length > 0 && <Commands commands={found} onChoose={choose} />}
        {trouble !== null && (
          <Text size="small" tone="danger" accessibilityLiveRegion="polite">
            {trouble}
          </Text>
        )}
        {pictures.length > 0 && <Attached pictures={pictures} onRemove={(key) => outbox.detach(key)} />}
        <View style={styles.bar}>
          {onClose && (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel="Back to the keys"
              hitSlop={ROUND_SLOP}
              onPress={onClose}
              style={({ pressed }) => [styles.round, pressed && styles.pressed]}
            >
              <Icon name="close" size={18} tone="fgMuted" />
            </Pressable>
          )}
          {draft === '' && (
            // A command only starts a message, and the text needs the room.
            <Pressable
              accessibilityRole="button"
              accessibilityLabel="Commands and skills"
              disabled={!live}
              hitSlop={ROUND_SLOP}
              onPress={() => {
                outbox.write('/')
                startTyping()
              }}
              style={({ pressed }) => [styles.round, pressed && styles.pressed, !live && styles.off]}
            >
              <Text mono tone="fgMuted" style={styles.slash}>
                /
              </Text>
            </Pressable>
          )}
          {takesPictures && (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel="Add pictures"
              hitSlop={ROUND_SLOP}
              onPress={() => {
                if (pictures.length >= MOST_PICTURES) return outbox.full()
                Keyboard.dismiss()
                navigation.navigate('AddPictures', { hostId: host.id, sessionId })
              }}
              style={({ pressed }) => [styles.round, pressed && styles.pressed]}
            >
              <Icon name="picture" size={18} tone="fgMuted" />
            </Pressable>
          )}
          <TextInput
            ref={input}
            multiline
            autoFocus={onClose !== undefined}
            value={draft}
            onChangeText={(text) => outbox.write(text)}
            accessibilityLabel={session ? `Message ${calledOf(session)}` : 'Message'}
            placeholder="Message"
            placeholderTextColor={styles.placeholder.color}
            cursorColor={styles.caret.color}
            selectionHandleColor={styles.caret.color}
            style={styles.input}
          />
          {stops && (
            // Beside Send, whose place never changes under a finger.
            <Pressable
              accessibilityRole="button"
              accessibilityLabel="Stop"
              accessibilityState={{ disabled: standing === 'held' }}
              disabled={standing === 'held'}
              hitSlop={ROUND_SLOP}
              onPress={() => stop.press()}
              style={({ pressed }) => [styles.round, pressed && styles.pressed, standing === 'held' && styles.off]}
            >
              <Icon name="stop" size={18} tone="danger" />
            </Pressable>
          )}
          <Pressable
            accessibilityRole="button"
            accessibilityLabel="Send"
            accessibilityState={{ disabled: !canSend }}
            disabled={!canSend}
            hitSlop={ROUND_SLOP}
            onPress={send}
            style={({ pressed }) => [styles.round, canSend && styles.ready, pressed && styles.pressed]}
          >
            <Icon name="send" size={18} tone={canSend ? 'accentText' : 'fgSubtle'} />
          </Pressable>
        </View>
      </View>
      <OverKeyboard />
    </View>
  )
}

/** The session's Stop, told of each change in what it does. */
function useStop(host: HostRuntime, sessionId: number, session: HostSession | null): Stop {
  const [stop] = useState(() => new Stop(() => host.request('session:interrupt', { hostSessionId: sessionId }), clock))
  const { state, since } = session ?? {}
  useEffect(() => () => stop.turned(), [stop, state, since])
  return stop
}

/** Answers the session's prompts for as long as its page is there. */
function useAnswering(host: HostRuntime, sessionId: number, onAnswered: ComposerProps['onAnswered']): Answering {
  const [answering] = useState(
    () =>
      new Answering(
        (promptId, answer) => host.request('session:answerPrompt', { hostSessionId: sessionId, promptId, answer }),
        onAnswered,
        clock
      )
  )
  return answering
}

/** As high as the keyboard, or as what the phone keeps for itself at its foot. */
function OverKeyboard() {
  const { bottom } = useSafeAreaInsets()
  const { height } = useReanimatedKeyboardAnimation()
  const room = useAnimatedStyle(() => ({ height: Math.max(bottom, -height.value) }))
  return <Animated.View style={room} />
}

/** The agent waits for an answer to something the host does not know, which is given in its terminal. */
function Asks({ waitsOn, onTerminal }: { waitsOn: string | null; onTerminal: () => void }) {
  const styles = useStyles()
  const reduced = useReducedMotion()
  return (
    <Animated.View
      entering={reduced ? undefined : FadeInDown.duration(motion.quick).easing(Easing.bezier(...motion.curve))}
      exiting={reduced ? undefined : FadeOutDown.duration(motion.quick)}
      accessibilityLiveRegion="polite"
      style={styles.asks}
    >
      <Icon name="ask" size={17} tone="warn" />
      <Text size="secondary" numberOfLines={3} style={styles.asksText}>
        {waitsOn === null ? 'Waiting for you' : waitsOnLine(waitsOn)}
      </Text>
      <Button small icon="terminal" label="Open terminal" onPress={onTerminal} />
    </Animated.View>
  )
}

function Commands({ commands, onChoose }: { commands: readonly Command[]; onChoose: (name: string) => void }) {
  const styles = useStyles()
  return (
    <ScrollView keyboardShouldPersistTaps="handled" style={styles.commands} accessibilityLabel="Commands and skills">
      {commands.map(({ name, description }, index) => (
        <Pressable
          key={name}
          accessibilityRole="button"
          onPress={() => onChoose(name)}
          style={({ pressed }) => [styles.command, index > 0 && styles.next, pressed && styles.pressed]}
        >
          <Text mono size="small" numberOfLines={1}>
            {`/${name}`}
          </Text>
          {description !== null && (
            <Text size="meta" tone="fgMuted" numberOfLines={1}>
              {description}
            </Text>
          )}
        </Pressable>
      ))}
    </ScrollView>
  )
}

/** What the session takes, read each time it comes to be `wanted`: the last one read stands until then. */
function useCommands(host: HostRuntime, session: HostSession | null, wanted: boolean): readonly Command[] {
  const [commands, setCommands] = useState<readonly Command[]>([])
  const { id, folder, backend } = session ?? {}
  useEffect(() => {
    if (!wanted || id === undefined || folder === undefined || backend === undefined) return
    let left = false
    readCommands(host, { id, folder, backend }).then(
      (read) => {
        if (!left) setCommands(read)
      },
      // Nothing is offered, and a command can still be typed.
      () => {}
    )
    return () => {
      left = true
    }
  }, [host, id, folder, backend, wanted])
  return commands
}

/** Drawn at 40, touched at 48. */
const ROUND_SLOP = (TOUCH - 40) / 2

const useStyles = makeStyles(({ colors }) => ({
  composer: { backgroundColor: colors.bg, borderTopWidth: 1, borderTopColor: colors.border },
  column: {
    width: '100%',
    maxWidth: 640,
    alignSelf: 'center',
    gap: space.sm,
    paddingHorizontal: space.md,
    paddingVertical: space.sm
  },
  bar: { flexDirection: 'row', alignItems: 'flex-end', gap: space.sm },
  round: {
    width: 40,
    height: 40,
    alignItems: 'center',
    justifyContent: 'center',
    borderWidth: 1,
    borderColor: colors.borderStrong,
    borderRadius: 20
  },
  ready: { borderColor: colors.accent },
  off: { opacity: 0.4 },
  pressed: { backgroundColor: colors.hover },
  slash: { fontSize: 16 },
  input: {
    flex: 1,
    minHeight: 40,
    maxHeight: 128,
    paddingHorizontal: 15,
    paddingTop: 8,
    paddingBottom: 8,
    includeFontPadding: false,
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: 20,
    backgroundColor: colors.surfaceSunken,
    color: colors.fg,
    fontFamily: type.body.fontFamily,
    fontSize: 16,
    textAlignVertical: 'center'
  },
  placeholder: { color: colors.fgSubtle },
  caret: { color: colors.accent },
  asks: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: space.sm,
    paddingVertical: space.sm,
    paddingLeft: space.md,
    paddingRight: space.sm,
    borderWidth: 1,
    borderColor: colors.borderStrong,
    borderRadius: radius.well,
    backgroundColor: colors.surfaceRaised
  },
  asksText: { flex: 1, minWidth: 0 },
  commands: {
    maxHeight: 220,
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: radius.island,
    backgroundColor: colors.surface
  },
  command: { minHeight: TOUCH, justifyContent: 'center', gap: 2, paddingHorizontal: 14, paddingVertical: space.sm },
  next: { borderTopWidth: 1, borderTopColor: colors.border }
}))
