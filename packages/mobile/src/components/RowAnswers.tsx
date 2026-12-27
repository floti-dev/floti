import { useLayoutEffect, useState } from 'react'
import { useWindowDimensions, View } from 'react-native'
import type { SessionPrompt } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { useStore } from '../hosts'
import type { HostRuntime } from '../runtime/types'
import { Answering, stateOf } from '../../../core/src/chat/answering'
import { clock } from '../session/clock'
import { control, makeStyles, space } from '../theme'
import { Button } from './Button'
import { Text } from './Text'

interface RowAnswersProps {
  host: HostRuntime
  sessionId: number
  prompt: SessionPrompt
  /** It is the page's first, whose Allow once is the page's main action. */
  first: boolean
  /** What stands over it: another there moves it, and the finger may have been meant for what was here before. */
  over: string
}

/** The answers to what a session asks, under its row. */
export function RowAnswers({ host, sessionId, prompt, first, over }: RowAnswersProps) {
  const styles = useStyles()
  const { fontScale } = useWindowDimensions()
  const [answering] = useState(
    () =>
      new Answering(
        (promptId, answer) => host.request('session:answerPrompt', { hostSessionId: sessionId, promptId, answer }),
        () => {},
        clock
      )
  )
  const { standing, reason } = stateOf(useStore(answering.last), prompt.id)
  useLayoutEffect(() => answering.came(), [answering, prompt.id, over])
  const rests = standing === 'asked' || standing === 'answered'
  return (
    <View style={styles.answers}>
      {reason !== null && (
        <Text size="small" tone={standing === 'refused' ? 'danger' : 'warn'} accessibilityLiveRegion="polite">
          {reason}
        </Text>
      )}
      {standing !== 'refused' && (
        // Side by side while their words fit.
        <View style={[styles.buttons, fontScale > 1.5 && styles.stacked]}>
          <Button
            wide
            kind={first ? 'primary' : 'plain'}
            label="Allow once"
            disabled={rests}
            onPress={() => answering.give(prompt, 'allowOnce')}
          />
          {prompt.answers.includes('deny') && (
            <Button wide label="Deny" disabled={rests} onPress={() => answering.give(prompt, 'deny')} />
          )}
        </View>
      )}
    </View>
  )
}

const useStyles = makeStyles(() => ({
  // They stand under the row's name.
  answers: {
    gap: space.sm,
    paddingLeft: space.xl + control.lead + control.leadGap,
    paddingRight: space.xl,
    paddingTop: space.xs,
    paddingBottom: 10
  },
  buttons: { flexDirection: 'row', gap: space.sm },
  stacked: { flexDirection: 'column' }
}))
