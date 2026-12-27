import { View } from 'react-native'
import Svg, { Circle, Path } from 'react-native-svg'
import type { HostSession, HostState, SessionState } from '../runtime/types'
import { type Colors, useTheme } from '../theme'
import { Icon } from './Icon'

/** Whether a host is connected, as a ring. What is beside it says the same in words. */
export function HostRing({ state, size = 9 }: { state: HostState; size?: number }) {
  const { colors } = useTheme()
  const borderColor = state.state === 'online' ? colors.success : colors.fgSubtle
  return <View style={{ width: size, height: size, borderRadius: size, borderWidth: 1.6, borderColor }} />
}

/** The word for a session's state as a colour role, or null for one its program does not tell. */
export const STATE_TONES: Record<SessionState, keyof Colors | null> = {
  working: 'success',
  waiting: 'warn',
  pending: 'fgSubtle',
  idle: 'fgSubtle',
  error: 'danger',
  crashed: 'danger',
  unknown: null
}

/** What a command's or a terminal's glyph takes from the state its program reports. */
export const glyphTone = (state: SessionState): keyof Colors => STATE_TONES[state] ?? 'fgMuted'

interface StateDotProps {
  session: Pick<HostSession, 'state'>
  /** In place of the state's own colour. */
  tone?: keyof Colors
  size?: number
}

/**
 * What a session is doing, as a mark of its own shape, or nothing for one its
 * program does not tell. Open, the ring says that something runs: the session
 * itself, or work it waits on, in a colour of its own.
 */
export function StateDot({ session: { state }, tone, size = 12 }: StateDotProps) {
  const { colors } = useTheme()
  const role = tone ?? (state === 'pending' ? 'hueBlue' : STATE_TONES[state])
  if (role === null) return null
  const color = colors[role]
  const runs = state === 'working' || state === 'pending' || state === 'unknown'
  return (
    <Svg width={size} height={size} viewBox="0 0 12 12" fill="none" stroke={color} strokeWidth={1.6} strokeLinecap="round">
      {state === 'waiting' ? (
        <Circle cx={6} cy={6} r={4} fill={color} stroke="none" />
      ) : state === 'error' || state === 'crashed' ? (
        <Path d="M2.8 2.8 9.2 9.2M9.2 2.8 2.8 9.2" />
      ) : runs ? (
        <Path d="M6 1.8A4.2 4.2 0 1 1 1.8 6" />
      ) : (
        <Circle cx={6} cy={6} r={3.4} strokeWidth={1.4} />
      )}
    </Svg>
  )
}

/** What a session is doing where its own mark does not stand: a command's is its glyph, in the tone of what it reports. */
export function SessionMark({ session }: { session: Pick<HostSession, 'state' | 'command'> }) {
  if (session.command === null) return <StateDot session={session} />
  return STATE_TONES[session.state] && <Icon name="terminal" size={16} tone={glyphTone(session.state)} />
}

/** A session's state in words. */
export const STATE_WORDS: Record<SessionState, string> = {
  working: 'Working',
  waiting: 'Needs you',
  pending: 'Waiting',
  idle: 'Idle',
  error: 'Error',
  crashed: 'Crashed',
  unknown: 'Running'
}
