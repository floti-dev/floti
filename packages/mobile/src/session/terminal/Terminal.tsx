import * as Clipboard from 'expo-clipboard'
import { type ReactNode, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { AppState, BackHandler, useWindowDimensions, View } from 'react-native'
import { useKeyboardHandler, useReanimatedKeyboardAnimation } from 'react-native-keyboard-controller'
import Animated, { useAnimatedProps, useAnimatedStyle } from 'react-native-reanimated'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { scheduleOnRN } from 'react-native-worklets'
import { TerminalView, type TerminalViewRef, type TypedStroke, wear } from '../../../modules/terminal/src'
import { OnSheet } from '../../components/ground'
import { OwnSwipe } from '../../components/OwnSwipe'
import { useStore } from '../../hosts'
import { terminalTextSize } from '../../native/storage'
import { coreTerminal } from '../../native/terminals'
import { useOpenLink } from '../../pages'
import type { HostRuntime, TerminalId } from '../../runtime/types'
import { control, makeStyles, radius, useTheme } from '../../theme'
import { Pinned, useRests } from '../Pager'
import { type Strip, StripView } from '../Strip'
import { clock } from '../clock'
import { barHeight, KeyBar } from './KeyBar'
import { leaveTerminals, returnToTerminals, terminalOf } from './live'
import { argbOf, terminalColors } from './look'
import { Modifiers } from './modifiers'
import { Ended, useInFront } from './parts'
import type { Held } from './size'
import { isNamedKey, type Stroke } from './strokes'
import { autocorrects, barKeys, readTyping } from './typing'

/** The size to read at until the user chose one, in dp. */
const TEXT_SIZE = 12.5

let textSize: number | null = null

/** What the user last pinched a terminal's text to, for every terminal. */
async function readTextSize(): Promise<number> {
  textSize ??= (await terminalTextSize.load().catch(() => null)) ?? TEXT_SIZE
  return textSize
}

function keepTextSize(size: number): void {
  textSize = size
  terminalTextSize.save(size).catch((error: unknown) => console.warn('Failed keeping the terminal’s text size:', error))
}

AppState.addEventListener('change', (state) => {
  if (state === 'background') leaveTerminals()
  else if (state === 'active') returnToTerminals()
})

const Sliding = Animated.createAnimatedComponent(TerminalView)

interface TerminalProps {
  host: HostRuntime
  /** Whose it is, a session's or a plain one. Another page is made for another. */
  terminal: TerminalId
  /** Whether the session can be typed into now. */
  live: boolean
  /** Whether the user is looking at it, with no page over it. The session has the phone's size only then. */
  showing: boolean
  /** The host has it no more, which its stream may never have said. It is as one that ended. */
  gone?: boolean
  /** What stands at its foot in place of the keys, for a session that has ended. */
  foot?: ReactNode
  /** What stands over the keys, or null for one that is the only page. */
  strip: Strip | null
  /** What writes a message in place of the keys, or null for a session that takes none. */
  messageBox: ((onClose: () => void) => ReactNode) | null
  /** Told what screen there is to see, and with null when this goes away. */
  onHeld: (held: Held | null) => void
}

/**
 * A session's terminal, drawn by the phone itself: its text at a size to read,
 * to drag, and to pinch or double tap for its whole width. Holding it selects
 * text. A tap opens the link under it, or the keyboard, which slides it up under
 * the keys. On its side there is no room for both, and the keyboard goes over
 * the keys. The session has the phone's size meanwhile. The core keeps it when this goes away. The keys stand on a sheet at
 * the foot, and what is unfolded on it takes their place.
 */
export function Terminal({ host, terminal: { kind, id }, live, showing, gone = false, foot: instead = null, strip, messageBox, onHeld }: TerminalProps) {
  const styles = useStyles()
  const openLink = useOpenLink()
  const inFront = useInFront()
  const { bottom, left, right } = useSafeAreaInsets()
  const { width, height } = useWindowDimensions()
  /** On its side the phone is low, and the keys are in one row. */
  const low = width > height
  const shown = useMemo(() => ({ host: host.id, kind, id }), [host, kind, id])
  const terminal = terminalOf(host, shown, clock, coreTerminal(host.id, shown))
  const over = useStore(terminal.ended)
  const ended = over || gone
  const held = useStore(terminal.held)
  const fits = useStore(terminal.fits)
  const corrects = useStore(autocorrects)
  const connection = useStore(host.state)
  const welcome = connection.state === 'online' ? connection.welcome : null
  const view = useRef<TerminalViewRef>(null)
  const [modifiers] = useState(() => new Modifiers(clock))
  /** The text's size, once what the user chose is known. */
  const [size, setSize] = useState<number | null>(null)
  const [writes, setWrites] = useState(false)
  const canType = live && !ended
  const boxed = writes && canType && messageBox !== null
  // One that is only passed on the way to another is not laid out for the phone.
  const still = useRests()
  const looking = showing && still && inFront && size !== null
  const [selects, setSelects] = useState(false)
  const [opened, setOpened] = useState(false)
  const unfolded = opened && strip !== null && showing && !boxed && !instead
  const own = useStore(barKeys)
  /** How high the sheet is with the keys on it. The terminal ends where it begins. */
  const foot = (strip ? control.strip : 0) + barHeight(own, low) + bottom
  const { lifted, sliding, rests, onFoot } = useFootOver(boxed ? 'box' : unfolded || instead ? 'other' : 'keys', foot, bottom, low)
  const theme = useTheme()
  const colors = useMemo(() => terminalColors(theme), [theme])
  // Before its first row is drawn: a layout effect comes ahead of the view, which waits for the text's size.
  useLayoutEffect(
    () => wear(argbOf(colors.ground), argbOf(colors.text), argbOf(colors.cursor), argbOf(colors.selection)),
    [colors]
  )

  useEffect(() => {
    let gone = false
    readTyping()
    void readTextSize().then((size) => {
      if (!gone) setSize(size)
    })
    return () => {
      gone = true
    }
  }, [])
  // What was held was for the prompt there was.
  useEffect(() => () => modifiers.keep([]), [modifiers, welcome])
  useEffect(() => onHeld(held), [held, onHeld])
  useEffect(() => () => onHeld(null), [onHeld])
  useEffect(() => {
    if (!looking) return
    terminal.look(true)
    return () => terminal.look(false)
  }, [looking, terminal])
  useEffect(() => {
    if (!boxed || !showing) return
    const back = BackHandler.addEventListener('hardwareBackPress', () => {
      setWrites(false)
      return true
    })
    return () => back.remove()
  }, [boxed, showing])

  useEffect(() => {
    if (!selects || !showing) return
    const back = BackHandler.addEventListener('hardwareBackPress', () => {
      void view.current?.unselect()
      return true
    })
    return () => back.remove()
  }, [selects, showing])

  /** Types what the keyboard gave, or a key of the bar, with what the bar holds down. */
  const type = (stroke: Stroke, byBar: boolean) => {
    if (!canType) return
    if (byBar) finish()
    const down = modifiers.take()
    terminal.type({
      ...stroke,
      ctrl: (stroke.ctrl ?? false) || (down.ctrl ?? false),
      alt: (stroke.alt ?? false) || (down.alt ?? false),
      shift: (stroke.shift ?? false) || (down.shift ?? false)
    })
    // The keyboard knows it as a letter.
    if (!byBar && (down.ctrl || down.alt || down.shift)) finish()
  }
  /** Has the keyboard begin a new line. What it was still composing is typed first. */
  const finish = () => {
    const left = view.current?.forget()
    if (left) terminal.typeLater(left)
  }
  const typed = ({ key, text, times, ctrl, alt, shift, pasted }: TypedStroke) => {
    if (pasted) {
      if (canType) terminal.paste(text)
      return
    }
    const held = { ctrl, alt, shift }
    if (text !== '') type({ text, ...held }, false)
    else if (isNamedKey(key)) type({ key, times, ...held }, false)
  }
  const paste = () => {
    if (!canType) return
    finish()
    terminal.paste(
      Clipboard.getStringAsync().catch((error: unknown) => {
        console.warn('Failed pasting:', error)
        return ''
      })
    )
  }

  return (
    <View style={[styles.terminal, { backgroundColor: colors.ground }]}>
      <View style={[styles.terminal, { marginBottom: foot, marginLeft: left, marginRight: right }]}>
        {size !== null && (
          <OwnSwipe>
            <Sliding
              ref={view}
              terminal={shown}
              showing={looking}
              // What is unfolded takes the keyboard's place too.
              types={canType && !unfolded}
              corrects={corrects}
              fits={fits}
              textSize={size}
              rests={rests}
              animatedProps={sliding}
              onRoom={({ nativeEvent: { cols, rows } }) => terminal.roomFor({ cols, rows })}
              onTextSize={({ nativeEvent }) => {
                setSize(nativeEvent.size)
                keepTextSize(nativeEvent.size)
              }}
              onTyped={({ nativeEvent }) => typed(nativeEvent)}
              onPaste={paste}
              onWheel={({ nativeEvent: { steps, col, row } }) => terminal.wheel({ steps, col, row })}
              onSelects={({ nativeEvent }) => setSelects(nativeEvent.on)}
              onLink={({ nativeEvent }) => openLink(nativeEvent.url)}
              style={styles.terminal}
            />
          </OwnSwipe>
        )}
        {ended && <Ended host={host} terminal={shown} held={held} says={!instead} />}
      </View>
      <Animated.View style={[styles.foot, lifted]} onLayout={({ nativeEvent }) => onFoot(nativeEvent.layout.height)}>
        <Pinned>
          {instead ? (
            instead
          ) : boxed ? (
            messageBox(() => setWrites(false))
          ) : (
            <OnSheet value={true}>
              <View style={[styles.sheet, { paddingBottom: bottom, paddingLeft: left, paddingRight: right }]}>
                {strip && <StripView strip={strip} open={unfolded} onOpen={setOpened} />}
                {!unfolded && (
                  <KeyBar
                    live={canType}
                    modifiers={modifiers}
                    under={strip !== null}
                    low={low}
                    onStroke={(stroke) => type(stroke, true)}
                    onPaste={paste}
                    onMessage={messageBox && (() => setWrites(true))}
                  />
                )}
              </View>
            </OnSheet>
          )}
        </Pinned>
      </Animated.View>
    </View>
  )
}

/**
 * What comes over the terminal from its foot: the sheet goes up with the
 * keyboard, and as much of the terminal is covered. `rests` is how much of it
 * is once nothing moves, which a full-screen program is resized for. The message
 * box stands on the keyboard by itself, and covers as much as it is higher than
 * the sheet with its keys. The unfolded strip is looked at and folded again, so
 * it covers the terminal and no program is resized for them, and nor is one
 * that has ended. Where the
 * phone is `low` the keyboard goes over the sheet and does not lift it.
 */
function useFootOver(shows: 'keys' | 'box' | 'other', foot: number, bottom: number, low: boolean) {
  const { height } = useReanimatedKeyboardAnimation()
  const [keyboard, setKeyboard] = useState(0)
  const [measured, setMeasured] = useState(0)
  useKeyboardHandler(
    {
      onEnd: (event) => {
        'worklet'
        scheduleOnRN(setKeyboard, event.height)
      }
    },
    []
  )
  const boxed = shows === 'box'
  const under = low ? foot : bottom
  const over = shows === 'keys' ? 0 : Math.max(0, measured - foot)
  const lifted = useAnimatedStyle(() => ({
    transform: [{ translateY: boxed || low ? 0 : -Math.max(0, -height.value - under) }]
  }))
  const sliding = useAnimatedProps(() => ({
    covered: over + (boxed ? 0 : Math.max(0, -height.value - under))
  }))
  return {
    lifted,
    sliding,
    rests: boxed ? over : Math.max(0, keyboard - under),
    onFoot: (height: number) => setMeasured(height)
  }
}

const useStyles = makeStyles(({ colors }) => ({
  terminal: { flex: 1 },
  foot: { position: 'absolute', left: 0, right: 0, bottom: 0 },
  sheet: { backgroundColor: colors.surface, borderTopLeftRadius: radius.sheet, borderTopRightRadius: radius.sheet }
}))
