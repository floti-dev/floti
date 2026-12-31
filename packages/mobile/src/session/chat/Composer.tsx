import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { Keyboard, Linking, Pressable, ScrollView, Text as NativeText, TextInput, type TextInputInstance, View } from 'react-native'
import { useReanimatedKeyboardAnimation } from 'react-native-keyboard-controller'
import Animated, { Easing, FadeInDown, FadeOutDown, useAnimatedStyle } from 'react-native-reanimated'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import type {
  ModelUse,
  PromptAnswer,
  SessionPrompt
} from '../../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { waitsOnLine } from '../../../../core/src/attention/waits'
import { Button } from '../../components/Button'
import { Facts } from '../../components/Facts'
import { OnSheet } from '../../components/ground'
import { Icon } from '../../components/Icon'
import { IconButton } from '../../components/IconButton'
import { StateDot } from '../../components/Marks'
import { Text } from '../../components/Text'
import { useStore } from '../../hosts'
import { useAppNavigation } from '../../navigation/types'
import { MOST_PICTURES } from '../../pictures/attachment'
import { Attached } from '../../pictures/Attached'
import type { HostRuntime, HostSession } from '../../runtime/types'
import { TalkMic, TalkWave } from '../../speech/TalkParts'
import { type TalkTrouble, useTalk } from '../../speech/useTalk'
import { control, makeStyles, motion, radius, space, TOUCH, type, useReducedMotion } from '../../theme'
import { clock } from '../clock'
import { Dimmed } from '../Pager'
import { type Strip, StripOver } from '../Strip'
import { Answering, stateOf } from '../../../../core/src/chat/answering'
import { type Command, commandIn, commandTyped, matching, readCommands } from '../../../../core/src/chat/commands'
import type { Outbox } from '../../../../core/src/chat/outbox'
import type { Stretch } from '../../../../core/src/speech/improved'
import { Cursor } from './cursor'
import { PromptCard } from './PromptCard'
import { piecesOf } from './marked'
import { Returns } from './returns'
import { offersStop, Stop } from '../../../../core/src/chat/stop'
import { contextFacts, modelName } from '../../../../core/src/chat/using'

interface ComposerProps {
  host: HostRuntime
  sessionId: number
  session: HostSession | null
  /** What the session is called, or null where that is not known. */
  name: string | null
  /** What the session's program is called. */
  agent: string
  outbox: Outbox
  /** Whether a message to the session can have pictures. */
  takesPictures: boolean
  /** The model that answers in it and how full its context is, or null where nothing says. */
  using: ModelUse | null
  /** Whether what the session is doing is known as it is now, and it can be written to. */
  live: boolean
  /** Whether the user is looking at it, with no page over it. */
  showing: boolean
  /** What stands over it, or null for a session that is the only page. */
  strip: Strip | null
  onTerminal: () => void
  /** The host gave the user's answer to a prompt. */
  onAnswered: (prompt: SessionPrompt, answer: PromptAnswer) => void
  /** Closes it, where it is over the terminal: it opens there to be typed in, and goes once something is sent. */
  onClose?: () => void
}

/** Where the user writes to the session, over the keyboard, with what the agent asks above it. */
export function Composer({ host, sessionId, session, name, agent, outbox, takesPictures, using, live, showing, strip, onTerminal, onAnswered, onClose }: ComposerProps) {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const to = name === null ? 'Message' : `Message ${name}`
  const { draft, pictures, trouble, back, marks } = useStore(outbox.view)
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
  // Each prompt its own card, which goes once it is answered.
  const card = !onClose && prompt && asked && asked.standing !== 'answered' ? { prompt, state: asked } : null
  const [writing, setWriting] = useState(false)
  const promptId = prompt?.id
  useLayoutEffect(() => {
    if (promptId !== undefined) answering.came()
  }, [answering, promptId])
  const startTyping = () => {
    // One that kept the focus as the keyboard was put away would not bring it back.
    if (!Keyboard.isVisible()) input.current?.blur()
    input.current?.focus()
  }
  const [cursor] = useState(() => new Cursor())
  const talk = useTalk({
    host,
    box: `${sessionId} ${onClose ? 'terminal' : 'chat'}`,
    outbox,
    cursor,
    showing,
    onOffer: () => {
      Keyboard.dismiss()
      navigation.navigate('Speech', { hostId: host.id })
    }
  })
  const talks = talk !== null && talk.doing !== 'rest'
  const [returns] = useState(() => new Returns(outbox))
  useLayoutEffect(() => {
    const caret = returns.caret(outbox, showing)
    if (caret === null) return
    cursor.moved(outbox, { start: caret, end: caret })
    // Whoever talked reads the words first, with the keyboard as it was.
    if (!back?.spoken) startTyping()
    input.current?.setSelection(caret, caret)
  }, [returns, cursor, outbox, back, showing])
  const choose = (name: string) => {
    outbox.write(`/${name} `)
    startTyping()
  }
  const send = () => {
    // Another page may be over it by now: what is sent goes to the session on show, and to no other.
    if (!showing) return
    const command = commandIn(commands, draft)
    // With pictures it is a message that names them first.
    const opens = command?.opensScreen === true && pictures.length === 0
    if (!outbox.send()) return
    if (opens) onTerminal()
    onClose?.()
  }
  return (
    <OnSheet value={true}>
      <View style={styles.sheet}>
        <StripOver strip={strip} showing={showing} />
        <Dimmed style={styles.column}>
          {!onClose && live && waiting && !prompt && <Asks waitsOn={waiting.detail} onTerminal={onTerminal} />}
          {card && (
            // Each its own: a finger on one is not on the next.
            <PromptCard
              key={card.prompt.id}
              prompt={card.prompt}
              agent={agent}
              state={card.state}
              live={live}
              onAnswer={(answer) => {
                if (showing) answering.give(card.prompt, answer)
              }}
              onTerminal={onTerminal}
            />
          )}
          {found.length > 0 && <Commands commands={found} onChoose={choose} />}
          {trouble !== null && (
            <Text size="small" tone="danger" accessibilityLiveRegion="polite" style={styles.trouble}>
              {trouble}
            </Text>
          )}
          {talk?.trouble && <Trouble trouble={talk.trouble} onAgain={talk.turnOn} />}
          {pictures.length > 0 && <Attached pictures={pictures} onRemove={(key) => outbox.detach(key)} />}
          <View style={[styles.box, (writing || talks) && styles.writing, talks && styles.talking]}>
            {!talks && (
              <View style={styles.glyphs}>
                {onClose && <IconButton icon="close" label="Back to the keys" onPress={onClose} />}
                {draft === '' && (
                  // A command only starts a message, and the text needs the room.
                  <IconButton
                    icon="slash"
                    label="Commands and skills"
                    disabled={!live}
                    onPress={() => {
                      outbox.write('/')
                      startTyping()
                    }}
                  />
                )}
                {takesPictures && (
                  <IconButton
                    icon="picture"
                    label="Add pictures"
                    onPress={() => {
                      if (pictures.length >= MOST_PICTURES) return outbox.full()
                      Keyboard.dismiss()
                      navigation.navigate('AddPictures', { hostId: host.id, sessionId })
                    }}
                  />
                )}
              </View>
            )}
            {/* It stays while the phone listens, with the keyboard. */}
            <View
              style={talks ? (draft === '' ? styles.unseen : styles.above) : styles.writes}
              pointerEvents={talks && draft === '' ? 'none' : 'auto'}
              // A tap above or under the text, which the input takes itself anywhere else.
              onStartShouldSetResponder={() => true}
              onResponderRelease={startTyping}
            >
              {draft === '' && !talks && (
                // The box's own would take a second line for a long name.
                <Text tone="fgSubtle" numberOfLines={1} style={styles.hint} accessible={false} importantForAccessibility="no">
                  {to}
                </Text>
              )}
              <TextInput
                ref={input}
                multiline
                autoFocus={onClose !== undefined}
                // Text inside it takes the place of its value.
                value={marks ? undefined : draft}
                onChangeText={(text) => {
                  outbox.write(text)
                  cursor.typed(outbox)
                  talk?.presses.away()
                }}
                onSelectionChange={({ nativeEvent }) => {
                  // Without the keyboard it is not the user who moves it: a text that is put in leaves it behind.
                  if (input.current?.isFocused()) cursor.moved(outbox, nativeEvent.selection)
                }}
                onFocus={() => setWriting(true)}
                onBlur={() => setWriting(false)}
                accessibilityLabel={to}
                cursorColor={styles.caret.color}
                selectionHandleColor={styles.caret.color}
                selectionColor={styles.selected.color}
                style={[styles.input, (talks || (!onClose && draft !== '' && !takesPictures)) && styles.first]}
              >
                {marks && <Marked draft={draft} marks={marks} />}
              </TextInput>
            </View>
            {talks && <TalkWave talk={talk} />}
            {stops && (
              // Beside Send, whose place never changes under a finger.
              <View style={styles.glyphs}>
                <IconButton
                  icon="stop"
                  label="Stop"
                  tone="danger"
                  disabled={standing === 'held'}
                  onPress={() => stop.press()}
                />
              </View>
            )}
            {talk !== null && <TalkMic talk={talk} disabled={!live} />}
            {/* While the agent asks, the answer is the one main action. */}
            <Send ready={canSend && !talks} main={card === null} onPress={send} />
          </View>
          {!onClose && <Using using={using} />}
        </Dimmed>
        <OverKeyboard />
      </View>
    </OnSheet>
  )
}

/** The draft with `marks` underlined, for inside its box. */
function Marked({ draft, marks }: { draft: string; marks: readonly Stretch[] }) {
  const styles = useStyles()
  return piecesOf(draft, marks).map(({ start, text, isMarked }) => (
    <NativeText key={start} style={isMarked && styles.marked}>
      {text}
    </NativeText>
  ))
}

/** Why nothing was written down, and what may put it right. */
function Trouble({ trouble: { text, helps }, onAgain }: { trouble: TalkTrouble; onAgain: () => void }) {
  const styles = useStyles()
  return (
    <View style={styles.talkTrouble}>
      <Text size="small" tone="danger" accessibilityLiveRegion="polite" style={styles.talkTroubleText}>
        {text}
      </Text>
      {helps === 'again' && <Button small label="Try again" onPress={onAgain} />}
      {helps === 'settings' && <Button small label="Open settings" onPress={() => void Linking.openSettings()} />}
    </View>
  )
}

/** Which model answers, and how full its context is. */
function Using({ using }: { using: ModelUse | null }) {
  const styles = useStyles()
  const context = contextFacts(using)
  const model = using?.model
  if (model === undefined && context === null) return null
  return (
    <View style={styles.using}>
      <Facts facts={[model && modelName(model)]} />
      {context !== null && (
        <Text size="meta" tone={context.tone === 'quiet' ? 'fgMuted' : context.tone} style={styles.context}>
          {context.says}
        </Text>
      )}
    </View>
  )
}

function Send({ ready, main, onPress }: { ready: boolean; main: boolean; onPress: () => void }) {
  const styles = useStyles()
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel="Send"
      accessibilityState={{ disabled: !ready }}
      disabled={!ready}
      hitSlop={(control.touch - SEND) / 2}
      onPress={onPress}
      style={({ pressed }) => [
        styles.send,
        ready && (main ? styles.main : styles.plain),
        pressed && (main ? styles.mainPressed : styles.plainPressed)
      ]}
    >
      <Icon name="send" tone={!ready ? 'off' : main ? 'bg' : 'fg'} />
    </Pressable>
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
      <View style={styles.lead}>
        <StateDot session={{ state: 'waiting' }} />
      </View>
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
      {commands.map(({ name, description }) => (
        <Pressable
          key={name}
          accessibilityRole="button"
          onPress={() => onChoose(name)}
          style={({ pressed }) => [styles.command, pressed && styles.plain]}
        >
          <Text mono size="secondary" numberOfLines={1}>
            {`/${name}`}
          </Text>
          {description !== null && (
            <Text size="small" tone="fgMuted" numberOfLines={1}>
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

/** How large Send is drawn. */
const SEND = 40
/** Above and under the text in the box. */
const INSET = 13
/** Under what stands in the box as high as `height`, so that it is in the middle of a box of one line. */
const under = (height: number) => (control.field - height) / 2 - control.line

const useStyles = makeStyles(({ colors, fills }) => ({
  sheet: { backgroundColor: colors.surface, borderTopLeftRadius: radius.sheet, borderTopRightRadius: radius.sheet },
  column: {
    width: '100%',
    maxWidth: 640,
    alignSelf: 'center',
    gap: space.md,
    paddingHorizontal: space.lg,
    paddingTop: space.md,
    paddingBottom: space.sm
  },
  trouble: { marginHorizontal: space.xs },
  marked: { textDecorationLine: 'underline', textDecorationStyle: 'dotted', textDecorationColor: colors.fgMuted },
  talkTrouble: { flexDirection: 'row', alignItems: 'center', gap: space.md, marginLeft: space.xs },
  talkTroubleText: { flex: 1, minWidth: 0 },
  box: {
    minHeight: control.field,
    flexDirection: 'row',
    // The text grows upward from the line its buttons stand on.
    alignItems: 'flex-end',
    // Always there, so that nothing moves when it is seen.
    borderWidth: control.line,
    borderColor: 'transparent',
    borderRadius: radius.field,
    backgroundColor: fills.sunken
  },
  writing: { borderColor: colors.accent },
  glyphs: { flexDirection: 'row', marginBottom: under(control.touch) },
  writes: {
    flexGrow: 1,
    flexShrink: 1,
    flexBasis: 0,
    width: 'auto',
    minWidth: 0,
    // The input is as high as its text: centred by the input itself, a line would leave its mark behind.
    minHeight: control.field - 2 * control.line,
    justifyContent: 'center'
  },
  /** While the phone listens, a text has a row of its own over the wave. */
  talking: { flexWrap: 'wrap', alignContent: 'flex-end' },
  above: { flexGrow: 0, flexShrink: 0, flexBasis: 'auto', width: '100%' },
  unseen: { position: 'absolute', left: 0, right: 0, opacity: 0 },
  hint: { position: 'absolute', left: space.xs, right: 0, top: INSET, includeFontPadding: false },
  input: {
    maxHeight: 134 - 2 * INSET,
    paddingHorizontal: space.xs,
    paddingVertical: 0,
    marginVertical: INSET,
    // Android draws the dotted marks over its own cut of the text. This cuts both at the field's edge,
    // which has no padding above or below so that no mark shows under a word that is out of sight.
    overflow: 'hidden',
    includeFontPadding: false,
    color: colors.fg,
    fontFamily: type.body.fontFamily,
    fontSize: type.body.fontSize
  },
  // Nothing stands before the text.
  first: { paddingLeft: space.lg - control.line },
  caret: { color: colors.accent },
  selected: { color: colors.accentSoftHover },
  send: {
    width: SEND,
    height: SEND,
    alignItems: 'center',
    justifyContent: 'center',
    marginBottom: under(SEND),
    marginRight: under(SEND),
    borderRadius: radius.segment,
    backgroundColor: 'transparent'
  },
  main: { backgroundColor: fills.main },
  mainPressed: { backgroundColor: fills.mainPressed },
  plain: { backgroundColor: fills.plain },
  plainPressed: { backgroundColor: fills.pressed },
  using: { flexDirection: 'row', gap: space.md, paddingHorizontal: space.xs },
  context: { marginLeft: 'auto', fontVariant: ['tabular-nums'] },
  asks: { flexDirection: 'row', alignItems: 'center', gap: control.leadGap, paddingLeft: space.xs },
  lead: { width: control.lead, alignItems: 'center' },
  asksText: { flex: 1, minWidth: 0 },
  // Its rows run from edge to edge of the sheet.
  commands: { maxHeight: 220, marginHorizontal: -space.lg },
  command: { minHeight: TOUCH, justifyContent: 'center', gap: 2, paddingHorizontal: space.xl, paddingVertical: space.sm }
}))
