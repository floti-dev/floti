import { useEffect, useRef, useState } from 'react'
import { Pressable, ScrollView, Text, TextInput, useColorScheme } from 'react-native'
import type { SessionRecord } from '../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { Connection } from '../modules/mobile-core/src'
import { listSessions, openHost, phoneKey } from './host'
import { SessionView } from './SessionView'
import { type Colors, DARK, LIGHT, reasonOf, styles } from './look'

type Listing =
  | { state: 'idle' }
  | { state: 'connecting' }
  | { state: 'failed'; reason: string }
  | { state: 'listed'; connection: Connection; sessions: SessionRecord[] }

/** The phone's key, a host's address and that host's sessions, one of which can be open. */
export function App() {
  const colors: Colors = useColorScheme() === 'dark' ? DARK : LIGHT
  const attempt = useRef(0)
  const [shown, setShown] = useState<SessionRecord>()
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
    const current = ++attempt.current
    const settle = (next: Listing) => {
      if (attempt.current === current) setListing(next)
    }
    if (listing.state === 'listed') void listing.connection.close()
    setShown(undefined)
    setListing({ state: 'connecting' })
    try {
      const connection = await openHost({ host, port: Number(port), user }, (reason) => {
        settle({ state: 'failed', reason: reasonOf(reason) })
      })
      settle({ state: 'listed', connection, sessions: await listSessions(connection) })
    } catch (error) {
      settle({ state: 'failed', reason: reasonOf(error) })
    }
  }

  if (listing.state === 'listed' && shown) {
    return (
      <SessionView
        key={shown.id}
        colors={colors}
        connection={listing.connection}
        session={shown}
        onBack={() => setShown(undefined)}
      />
    )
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
          {listing.sessions.length === 0 && <Text style={text}>No sessions</Text>}
          {listing.sessions.map((session) => (
            <Pressable
              accessibilityRole="button"
              key={session.id}
              onPress={() => setShown(session)}
              style={[styles.row, { borderColor: colors.line }]}
            >
              <Text style={text}>{session.label ?? session.name}</Text>
              <Text style={[styles.mono, { color: colors.muted }]}>
                {session.backend} · {session.status}
              </Text>
              <Text numberOfLines={1} ellipsizeMode="head" style={[styles.mono, { color: colors.muted }]}>
                {session.cwd}
              </Text>
            </Pressable>
          ))}
        </>
      )}
    </ScrollView>
  )
}
