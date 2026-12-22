import { useEffect, useState } from 'react'
import { Pressable, ScrollView, Text, View } from 'react-native'
import type {
  ConversationBlock,
  ConversationSnapshot,
  SessionRecord
} from '../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { Connection } from '../modules/mobile-core/src'
import { followConversation, watchTerminal } from './host'
import { type Colors, reasonOf, styles } from './look'

/** How much of the terminal's end is shown, in characters. */
const TERMINAL_SHOWN = 1200

/** One session: what is said in it as it is said, and its terminal's bytes as they come. */
export function SessionView({
  colors,
  connection,
  session,
  onBack
}: {
  colors: Colors
  connection: Connection
  session: SessionRecord
  onBack: () => void
}) {
  const [conversation, setConversation] = useState<ConversationSnapshot>()
  const [terminal, setTerminal] = useState({ received: 0, end: '' })
  const [ended, setEnded] = useState<string>()

  useEffect(() => {
    const decoder = new TextDecoder()
    const stops: (() => void)[] = []
    try {
      stops.push(
        followConversation(connection, session.id, setConversation, (reason) => setEnded(reasonOf(reason))),
        watchTerminal(
          connection,
          session.id,
          (bytes) => {
            const text = decoder.decode(bytes, { stream: true })
            setTerminal(({ received, end }) => ({
              received: received + bytes.length,
              end: (end + text).slice(-TERMINAL_SHOWN)
            }))
          },
          (reason) => setEnded(reasonOf(reason))
        )
      )
    } catch (error) {
      setEnded(reasonOf(error))
    }
    return () => {
      for (const stop of stops) stop()
    }
  }, [connection, session.id])

  const text = { color: colors.text }
  const muted = { color: colors.muted }
  return (
    <ScrollView style={{ backgroundColor: colors.ground }} contentContainerStyle={styles.page}>
      <Pressable accessibilityRole="button" onPress={onBack} style={[styles.button, { borderColor: colors.line }]}>
        <Text style={text}>Back</Text>
      </Pressable>
      <Text style={[styles.title, text]}>{session.label ?? session.name}</Text>
      {ended && <Text style={text}>{ended}</Text>}
      <Text style={muted}>Conversation, {conversation?.state ?? 'loading'}</Text>
      {conversation?.blocks.map((block) => (
        <View key={block.id} style={[styles.row, { borderColor: colors.line }]}>
          <Text style={muted}>{block.kind}</Text>
          <Text style={text}>{saidIn(block)}</Text>
        </View>
      ))}
      <Text style={muted}>Terminal, {terminal.received} bytes</Text>
      <Text style={[styles.mono, text]}>{printable(terminal.end)}</Text>
    </ScrollView>
  )
}

function saidIn(block: ConversationBlock): string {
  return block.kind === 'tool' ? `${block.name} ${block.summary}` : block.text
}

/** Raw terminal output with its escape characters made visible. */
function printable(output: string): string {
  return output.replaceAll('\u001b', '␛').replaceAll('\r', '')
}
