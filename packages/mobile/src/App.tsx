import { useEffect, useState } from 'react'
import { Pressable, ScrollView, StyleSheet, Text, TextInput, useColorScheme, View } from 'react-native'
import type { SessionRecord } from '../../../crates/floti-protocol/generated/floti-protocol.generated'
import { listSessions, phoneKey } from './host'

type Listing =
  | { state: 'idle' }
  | { state: 'connecting' }
  | { state: 'failed'; reason: string }
  | { state: 'listed'; sessions: SessionRecord[]; hostKey: string | undefined }

/** One screen: the phone's key, a host's address and that host's sessions. */
export function App() {
  const colors = useColorScheme() === 'dark' ? DARK : LIGHT
  const [key, setKey] = useState('')
  const [host, setHost] = useState('10.0.2.2')
  const [port, setPort] = useState('2222')
  const [user, setUser] = useState('me')
  const [listing, setListing] = useState<Listing>({ state: 'idle' })

  useEffect(() => {
    phoneKey().then(
      ({ line, protection }) => setKey(`${line}\nHeld in: ${protection}`),
      (error: unknown) => setKey(reasonOf(error))
    )
  }, [])

  async function onConnect() {
    setListing({ state: 'connecting' })
    try {
      const { sessions, pins } = await listSessions({ host, port: Number(port), user })
      setListing({ state: 'listed', sessions, hostKey: pins.flotiHostKey })
    } catch (error) {
      setListing({ state: 'failed', reason: reasonOf(error) })
    }
  }

  const text = { color: colors.text }
  const field = [styles.field, text, { borderColor: colors.line }]
  return (
    <ScrollView
      style={{ backgroundColor: colors.ground }}
      contentContainerStyle={styles.page}
      keyboardShouldPersistTaps="handled"
    >
      <Text style={[styles.title, text]}>Floti</Text>
      <Text style={{ color: colors.muted }}>This phone's SSH key</Text>
      <Text selectable testID="phone-key" style={[styles.mono, text]}>
        {key}
      </Text>
      <TextInput accessibilityLabel="Host" style={field} value={host} onChangeText={setHost} autoCapitalize="none" />
      <TextInput accessibilityLabel="Port" style={field} value={port} onChangeText={setPort} inputMode="numeric" />
      <TextInput accessibilityLabel="User" style={field} value={user} onChangeText={setUser} autoCapitalize="none" />
      <Pressable
        accessibilityRole="button"
        disabled={listing.state === 'connecting'}
        onPress={() => void onConnect()}
        style={[styles.button, { borderColor: colors.line }]}
      >
        <Text style={text}>{listing.state === 'connecting' ? 'Connecting' : 'Connect'}</Text>
      </Pressable>
      {listing.state === 'failed' && <Text style={text}>{listing.reason}</Text>}
      {listing.state === 'listed' && (
        <>
          <Text style={{ color: colors.muted }}>Host key {listing.hostKey?.slice(0, 16)}, pinned</Text>
          {listing.sessions.length === 0 && <Text style={text}>No sessions</Text>}
          {listing.sessions.map((session) => (
            <View key={session.id} style={[styles.row, { borderColor: colors.line }]}>
              <Text style={text}>{session.label ?? session.name}</Text>
              <Text style={[styles.mono, { color: colors.muted }]}>
                {session.backend} · {session.status}
              </Text>
              <Text numberOfLines={1} ellipsizeMode="head" style={[styles.mono, { color: colors.muted }]}>
                {session.cwd}
              </Text>
            </View>
          ))}
        </>
      )}
    </ScrollView>
  )
}

/** What to say of an error. The core's typed ones have a tag and fields, and no words of their own. */
function reasonOf(error: unknown): string {
  if (typeof error === 'object' && error !== null && 'inner' in error) return `${String(error)} ${JSON.stringify(error.inner)}`
  return error instanceof Error ? error.message : String(error)
}

const LIGHT = { ground: '#ffffff', text: '#1a1a1a', muted: '#6b6b6b', line: '#dddddd' }
const DARK = { ground: '#161616', text: '#ededed', muted: '#9a9a9a', line: '#333333' }

const styles = StyleSheet.create({
  page: { padding: 16, paddingTop: 56, gap: 12 },
  title: { fontSize: 22, fontWeight: '500' },
  mono: { fontFamily: 'monospace', fontSize: 12 },
  field: { borderWidth: StyleSheet.hairlineWidth, borderRadius: 8, paddingHorizontal: 12, paddingVertical: 10 },
  button: { borderWidth: StyleSheet.hairlineWidth, borderRadius: 8, padding: 12, alignItems: 'center' },
  row: { borderWidth: StyleSheet.hairlineWidth, borderRadius: 8, padding: 12, gap: 4 }
})
