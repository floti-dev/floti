import { View } from 'react-native'
import type { HostState, SessionState } from '../runtime/types'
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

/** A session's state in words. */
export const STATE_WORDS: Record<SessionState, string> = {
  working: 'Working',
  waiting: 'Needs you',
  idle: 'Idle',
  error: 'Error',
  unknown: 'Running'
}
