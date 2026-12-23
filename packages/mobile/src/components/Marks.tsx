import { View } from 'react-native'
import type { HostSession, HostState, SessionState } from '../runtime/types'
import { type Colors, useTheme } from '../theme'

/** Whether a host is connected, as a ring. What is beside it says the same in words. */
export function HostRing({ state, size = 7 }: { state: HostState; size?: number }) {
  const { colors } = useTheme()
  const borderColor = state.state === 'online' ? colors.success : colors.warn
  return <View style={{ width: size, height: size, borderRadius: size, borderWidth: 1.5, borderColor }} />
}

/** A session's state as a colour role, or null for one its program does not tell. */
export const STATE_TONES: Record<SessionState, keyof Colors | null> = {
  working: 'accent',
  waiting: 'warn',
  idle: 'success',
  error: 'danger',
  unknown: null
}

interface StateDotProps {
  session: Pick<HostSession, 'state' | 'behind'>
  /** In place of the state's own colour. */
  tone?: keyof Colors
  size?: number
}

/**
 * What a session is doing, as a dot, or nothing for one its program does not
 * tell. It is a ring while only work it left running goes on.
 */
export function StateDot({ session: { state, behind }, tone, size = 6 }: StateDotProps) {
  const { colors } = useTheme()
  const role = tone ?? STATE_TONES[state]
  if (role === null) return null
  const fill = behind ? { borderWidth: 1.5, borderColor: colors[role] } : { backgroundColor: colors[role] }
  return <View style={[{ width: size, height: size, borderRadius: size / 2 }, fill]} />
}

/** A session's state in words. */
export const STATE_WORDS: Record<SessionState, string> = {
  working: 'Working',
  waiting: 'Needs you',
  idle: 'Idle',
  error: 'Error',
  unknown: 'Running'
}
