import { useEffect, useRef, useState } from 'react'
import { Keyboard, Pressable, ScrollView, TextInput, type TextInputInstance, View } from 'react-native'
import { useReanimatedKeyboardAnimation } from 'react-native-keyboard-controller'
import Animated, { Easing, FadeInDown, FadeOutDown, useAnimatedStyle } from 'react-native-reanimated'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { waitsOnLine } from '../../../../core/src/attention/waits'
import { Button } from '../../components/Button'
import { Icon } from '../../components/Icon'
import { Text } from '../../components/Text'
import { useStore } from '../../hosts'
import { type HostRuntime, type HostSession, RequestFailed } from '../../runtime/types'
import { makeStyles, motion, radius, space, TOUCH, type, useReducedMotion } from '../../theme'
import { interrupt } from '../turns'
import { type Command, commandTyped, matching, readCommands } from './commands'
import type { Outbox } from './outbox'

interface ComposerProps {
  host: HostRuntime
  session: HostSession | null
  outbox: Outbox
  /** Whether what the session is doing is known as it is now, and it can be written to. */
  live: boolean
  onTerminal: () => void
}

/** Where the user writes to the session, over the keyboard, with what the agent asks above it. */
export function Composer({ host, session, outbox, live, onTerminal }: ComposerProps) {
  const styles = useStyles()
  const { draft } = useStore(outbox.view)
  const input = useRef<TextInputInstance>(null)
  const typed = commandTyped(draft)
  const commands = useCommands(host, session, live && typed !== null)
  const found = typed === null ? [] : matching(commands, typed)
  const canSend = live && draft.trim() !== ''
  const stop = useStop(host, session)
  const stops = live && session?.state === 'working' && draft.trim() === '' && stop !== null
  const startTyping = () => {
    // One that kept the focus as the keyboard was put away would not bring it back.
    if (!Keyboard.isVisible()) input.current?.blur()
    input.current?.focus()
  }
  const choose = (name: string) => {
    outbox.write(`/${name} `)
    startTyping()
  }
  return (
    <View style={styles.composer}>
      <View style={styles.column}>
        {live && session?.state === 'waiting' && <Asks waitsOn={session.detail} onTerminal={onTerminal} />}
        {found.length > 0 && <Commands commands={found} onChoose={choose} />}
        <View style={styles.bar}>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel="Commands and skills"
            disabled={!live}
            hitSlop={ROUND_SLOP}
            onPress={() => {
              if (draft === '') outbox.write('/')
              startTyping()
            }}
            style={({ pressed }) => [styles.round, pressed && styles.pressed, (!live || draft !== '') && styles.off]}
          >
            <Text mono tone="fgMuted" style={styles.slash}>
              /
            </Text>
          </Pressable>
          <TextInput
            ref={input}
            multiline
            value={draft}
            onChangeText={(text) => outbox.write(text)}
            accessibilityLabel="Message"
            placeholder={session ? `Message ${session.name}` : 'Message'}
            placeholderTextColor={styles.placeholder.color}
            cursorColor={styles.caret.color}
            selectionHandleColor={styles.caret.color}
            style={styles.input}
          />
          {stops ? (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel="Stop"
              hitSlop={ROUND_SLOP}
              onPress={stop}
              style={({ pressed }) => [styles.round, pressed && styles.pressed]}
            >
              <Icon name="stop" size={18} />
            </Pressable>
          ) : (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel="Send"
              accessibilityState={{ disabled: !canSend }}
              disabled={!canSend}
              hitSlop={ROUND_SLOP}
              onPress={() => outbox.send()}
              style={({ pressed }) => [styles.round, canSend && styles.ready, pressed && styles.pressed]}
            >
              <Icon name="send" size={18} tone={canSend ? 'accentText' : 'fgSubtle'} />
            </Pressable>
          )}
        </View>
      </View>
      <OverKeyboard />
    </View>
  )
}

/** Stops the turn the session is in, or null when its host will not, as for a program with no key for it. */
function useStop(host: HostRuntime, session: HostSession | null): (() => void) | null {
  const [refused, setRefused] = useState(false)
  const asking = useRef(false)
  if (refused || session === null) return null
  return () => {
    // A second key could mean something else to the program.
    if (asking.current) return
    asking.current = true
    interrupt(host, session.id)
      .catch((error: unknown) => {
        if (error instanceof RequestFailed && error.kind === 'refused') setRefused(true)
      })
      .finally(() => {
        asking.current = false
      })
  }
}

/** As high as the keyboard, or as what the phone keeps for itself at its foot. */
function OverKeyboard() {
  const { bottom } = useSafeAreaInsets()
  const { height } = useReanimatedKeyboardAnimation()
  const room = useAnimatedStyle(() => ({ height: Math.max(bottom, -height.value) }))
  return <Animated.View style={room} />
}

/** The agent waits for an answer, which is given in its terminal. */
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
            <Text size="meta" tone="fgMuted" numberOfLines={2}>
              {description}
            </Text>
          )}
        </Pressable>
      ))}
    </ScrollView>
  )
}

const NONE: readonly Command[] = []

/** What the session has, read once it is `wanted`, and again the next time when it could not be. */
function useCommands(host: HostRuntime, session: HostSession | null, wanted: boolean): readonly Command[] {
  const [commands, setCommands] = useState<readonly Command[] | null>(null)
  const { id, folder, backend } = session ?? {}
  const missing = commands === null
  useEffect(() => {
    if (!wanted || !missing || id === undefined || folder === undefined || backend === undefined) return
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
  }, [host, id, folder, backend, wanted, missing])
  return commands ?? NONE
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
