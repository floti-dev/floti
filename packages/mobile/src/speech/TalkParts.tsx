import { useKeepAwake } from 'expo-keep-awake'
import { useMemo, useState } from 'react'
import { View } from 'react-native'
import { Gesture, GestureDetector } from 'react-native-gesture-handler'
import Svg, { Circle, Rect } from 'react-native-svg'
import type { TalkHeard } from '../../../core/src/speech/talking'
import { Icon } from '../components/Icon'
import { IconButton } from '../components/IconButton'
import { Spinner } from '../components/Spinner'
import { Text } from '../components/Text'
import { useStore } from '../hosts'
import { control, makeStyles, radius, space, useTheme } from '../theme'
import type { Talk } from './useTalk'

const WAVE = 28
const BAR = 2.5
/** From one bar to the next. */
const PITCH = 6

/** What takes the box's row while the phone listens and the computer writes: the cross, how loud it was, and for how long. */
export function TalkWave({ talk }: { talk: Talk }) {
  const styles = useStyles()
  // The phone would lock itself on somebody who talks for long.
  useKeepAwake('floti-talk')
  const { levels, seconds } = useStore(talk.heard)
  const isWriting = talk.doing === 'writing'
  return (
    <>
      <View style={styles.cross}>
        <IconButton icon="close" label="Discard" onPress={talk.discard} />
      </View>
      <View accessible accessibilityLabel={isWriting ? 'Writing' : 'Listening'} accessibilityLiveRegion="polite" style={styles.heard}>
        <Wave levels={levels} still={isWriting} />
        {/* Its place stays, so nothing moves when the talking ends. */}
        <Text mono size="small" tone="fgMuted" style={[styles.time, isWriting && styles.unseen]}>
          {`${Math.floor(seconds / 60)}:${String(Math.floor(seconds) % 60).padStart(2, '0')}`}
        </Text>
      </View>
    </>
  )
}

/** How loud it was, the latest at the right, or `still`, a line of dots. */
function Wave({ levels, still }: { levels: TalkHeard['levels']; still: boolean }) {
  const styles = useStyles()
  const { tones } = useTheme()
  const [width, setWidth] = useState(0)
  const bars = Math.max(0, Math.floor((width - BAR) / PITCH) + 1)
  const from = width - BAR - (bars - 1) * PITCH
  return (
    <View style={styles.wave} onLayout={({ nativeEvent }) => setWidth(nativeEvent.layout.width)}>
      <Svg width={width} height={WAVE}>
        {Array.from({ length: bars }, (_, at) => {
          const loud = still ? 0 : (levels[levels.length - bars + at] ?? 0)
          const tall = Math.max(BAR, loud * WAVE)
          return (
            <Rect
              key={at}
              x={from + at * PITCH}
              y={(WAVE - tall) / 2}
              width={BAR}
              height={tall}
              rx={BAR / 2}
              fill={still ? tones.fgSubtle : tones.fg}
              opacity={still ? 1 : Math.min(1, 0.28 + (at / bars) * 1.1)}
            />
          )
        })}
      </Svg>
    </View>
  )
}

/** The microphone: held to talk, or pressed once to start and once to stop. */
export function TalkMic({ talk, disabled }: { talk: Talk; disabled: boolean }) {
  const styles = useStyles()
  const { doing, download, presses } = talk
  const isOn = doing === 'listening'
  const isOff = disabled && doing === 'rest'
  // It takes the finger at once and keeps it, wherever that goes: a page would turn under it otherwise.
  const held = useMemo(
    () =>
      Gesture.LongPress()
        .minDuration(0)
        .maxDistance(10_000)
        .shouldCancelWhenOutside(false)
        .enabled(!isOff)
        .runOnJS(true)
        .onStart(() => presses.press())
        .onEnd(() => presses.release()),
    [presses, isOff]
  )
  return (
    <GestureDetector gesture={held}>
      <View
        accessible
        accessibilityRole="button"
        accessibilityLabel="Talk"
        accessibilityState={{ disabled: isOff, selected: isOn, busy: doing === 'writing' }}
        accessibilityActions={[{ name: 'activate' }]}
        onAccessibilityAction={() => {
          if (!isOff) presses.toggle()
        }}
        style={styles.mic}
      >
        {/* Always there: Android drops the corners of a ground given only at the press. */}
        <View style={[styles.ground, isOn && styles.on]} />
        {doing === 'writing' ? <Spinner /> : <Icon name="microphone" tone={isOff ? 'off' : isOn ? 'bg' : 'fgMuted'} />}
        {download !== null && doing === 'rest' && <Downloaded share={download} />}
      </View>
    </GestureDetector>
  )
}

const RING = 34
const LINE = 1.5

/** How much of the download is here, round the microphone. */
function Downloaded({ share }: { share: number }) {
  const styles = useStyles()
  const { tones, fills } = useTheme()
  const r = (RING - LINE) / 2
  const round = 2 * Math.PI * r
  const ring = { cx: RING / 2, cy: RING / 2, r, fill: 'none', strokeWidth: LINE }
  return (
    <View pointerEvents="none" style={styles.ring}>
      <Svg width={RING} height={RING}>
        <Circle {...ring} stroke={fills.strong} />
        {share > 0 && (
          <Circle {...ring} stroke={tones.fg} strokeLinecap="round" strokeDasharray={[round * Math.min(1, share), round]} transform={`rotate(-90 ${RING / 2} ${RING / 2})`} />
        )}
      </Svg>
    </View>
  )
}

const MIC = 40
/** Under what stands in the box as high as `height`, as the rest of its row is. */
const under = (height: number) => (control.field - height) / 2 - control.line

const useStyles = makeStyles(({ fills }) => ({
  cross: { marginBottom: under(control.touch) },
  heard: { flex: 1, minWidth: 0, height: control.touch, marginBottom: under(control.touch), flexDirection: 'row', alignItems: 'center', gap: space.sm },
  wave: { flex: 1, minWidth: 0, height: WAVE },
  time: { minWidth: 34, marginRight: space.xs, textAlign: 'right' },
  unseen: { opacity: 0 },
  mic: { width: control.touch, height: control.touch, marginBottom: under(control.touch), alignItems: 'center', justifyContent: 'center' },
  ground: { position: 'absolute', width: MIC, height: MIC, borderRadius: radius.segment, backgroundColor: fills.main, opacity: 0 },
  on: { opacity: 1 },
  ring: { position: 'absolute' }
}))
