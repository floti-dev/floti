import { useEffect, useRef, useState } from 'react'
import { AppState, ScrollView, type ScrollViewInstance, StyleSheet, View } from 'react-native'
import { Text } from '../../components/Text'
import { fitToPhone } from '../../native/storage'
import type { HostRuntime, TerminalId } from '../../runtime/types'
import { makeStyles, radius, space } from '../../theme'
import { useLastLines } from '../ending'
import type { Held } from './size'

let fit: Promise<boolean> | null = null

/** What the user last chose, for every terminal. */
export function readFit(): Promise<boolean> {
  fit ??= fitToPhone.load().catch(() => false)
  return fit
}

export function keepFit(on: boolean): void {
  fit = Promise.resolve(on)
  fitToPhone.save(on).catch((error: unknown) => console.warn('Failed keeping how terminals are laid out:', error))
}

/** Whether the app is in front, a system sheet over it or not. */
export function useInFront(): boolean {
  const [inFront, setInFront] = useState(AppState.currentState !== 'background')
  useEffect(() => {
    const following = AppState.addEventListener('change', (state) => setInFront(state !== 'background'))
    return () => following.remove()
  }, [])
  return inFront
}

interface EndedProps {
  host: HostRuntime
  terminal: TerminalId
  /** The screen there is of it. */
  held: Held | null
  /** Whether it says that it ended: a session's foot does by itself. */
  says: boolean
}

/**
 * Over a terminal whose session ended, or its shell: the last lines of a
 * session that was not followed to its end, such as what one that crashed
 * wrote, and otherwise that it ended, in its place where there is no screen of
 * it and at its foot where there is.
 */
export function Ended({ host, terminal: { kind, id }, held, says }: EndedProps) {
  const styles = useStyles()
  const lines = useLastLines(host, id, kind === 'session' && held?.until !== null)
  const last = useRef<ScrollViewInstance>(null)
  if (held || lines.length > 0) {
    return (
      <>
        {lines.length > 0 && (
          <ScrollView
            ref={last}
            style={styles.lines}
            contentContainerStyle={styles.last}
            // The end is what says why.
            onContentSizeChange={() => last.current?.scrollToEnd({ animated: false })}
          >
            <Text size="small" mono selectable>
              {lines.join('\n')}
            </Text>
          </ScrollView>
        )}
        {says && (
          <View style={styles.ended}>
            <Text size="small" tone="fgMuted">
              Terminal closed
            </Text>
          </View>
        )}
      </>
    )
  }
  return (
    <View style={styles.none}>
      <Text size="strong" style={styles.centered}>
        {kind === 'session' ? 'This session has ended' : 'This terminal has closed'}
      </Text>
    </View>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  lines: { ...StyleSheet.absoluteFill, backgroundColor: colors.bg },
  // Clear of what stands at the foot.
  last: { flexGrow: 1, padding: space.md, paddingBottom: space.xxl },
  none: {
    ...StyleSheet.absoluteFill,
    alignItems: 'center',
    gap: space.md,
    paddingTop: 56,
    paddingHorizontal: space.xxl,
    backgroundColor: colors.bg
  },
  centered: { textAlign: 'center' },
  ended: {
    position: 'absolute',
    left: 0,
    right: 0,
    // On under the corners of the sheet at the foot.
    bottom: -radius.sheet,
    paddingHorizontal: space.xl,
    paddingTop: space.md,
    paddingBottom: space.md + radius.sheet,
    backgroundColor: colors.bg
  }
}))
