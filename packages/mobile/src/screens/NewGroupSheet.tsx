import { useState } from 'react'
import { Pressable, ScrollView, useWindowDimensions, View } from 'react-native'
import { Button, Buttons } from '../components/Button'
import { Field } from '../components/Field'
import { BackendMark, Icon } from '../components/Icon'
import { Island } from '../components/Island'
import { Segments } from '../components/Segments'
import { Sheet } from '../components/Sheet'
import { Text } from '../components/Text'
import { useHosts, useHostsNow } from '../hosts'
import { calledOf, folderName, isLive } from '../hosts/home'
import { whyAway, whyFailed } from '../launch/reasons'
import type { PageProps } from '../navigation/types'
import { control, makeStyles, space } from '../theme'

/** Makes a group: its name, and the sessions in it from the start, in the order they are picked. */
export function NewGroupSheet({ navigation }: PageProps<'NewGroup'>) {
  const styles = useStyles()
  const { height } = useWindowDimensions()
  const hosts = useHosts()
  const able = useHostsNow().filter(({ panels }) => panels.groups !== null)
  const [chosen, setChosen] = useState<string | null>(null)
  const on = able.find(({ host }) => host.id === chosen) ?? able.find(isLive) ?? able[0]
  const [name, setName] = useState('')
  const [picked, setPicked] = useState<readonly string[]>([])
  const [saving, setSaving] = useState(false)
  const [refusal, setRefusal] = useState<string | null>(null)
  if (!on) {
    return (
      <Sheet title="New group">
        <Text size="secondary" tone="warn">
          Not connected.
        </Text>
      </Sheet>
    )
  }
  const { host } = on
  const sessions = on.sessions.list.flatMap((session) =>
    session.parentId === null && session.command === null && session.thread !== undefined ? [{ session, thread: session.thread }] : []
  )
  const members = picked.filter((thread) => sessions.some((each) => each.thread === thread))
  const away = whyAway(on.state, host)
  const off = saving || away !== null || name.trim() === '' || members.length === 0
  const save = () => {
    const runtime = hosts.get(host.id)
    if (off || !runtime) return
    setSaving(true)
    setRefusal(null)
    runtime.request('groups:add', { name: name.trim(), sessions: [...members] }).then(
      ({ id }) => {
        // Closed meanwhile: it is in the list like any other.
        if (navigation.isFocused()) navigation.replace('Session', { hostId: host.id, group: id, sessionId: null })
      },
      (error: unknown) => {
        setSaving(false)
        setRefusal(whyFailed(error, host))
      }
    )
  }
  const problem = away ?? refusal
  return (
    <Sheet title="New group">
      {able.length > 1 && (
        <Segments
          label="Host"
          options={able.map((each) => each.host)}
          chosen={host.id}
          disabled={saving}
          onChoose={(id) => {
            setChosen(id)
            setPicked([])
            setRefusal(null)
          }}
        />
      )}
      <Field label="Name" value={name} onChangeText={setName} editable={!saving} returnKeyType="done" />
      <ScrollView nestedScrollEnabled keyboardShouldPersistTaps="handled" style={[styles.sessions, { maxHeight: height * 0.4 }]} contentContainerStyle={styles.list}>
        {sessions.length === 0 ? (
          <Text size="secondary" tone="fgMuted">
            No sessions running.
          </Text>
        ) : (
          <Island>
            {sessions.map(({ session, thread }) => {
              const isIn = members.includes(thread)
              return (
                <Pressable
                  key={thread}
                  accessibilityRole="checkbox"
                  accessibilityLabel={`${calledOf(session)}, ${folderName(session.folder)}`}
                  accessibilityState={{ checked: isIn, disabled: saving }}
                  disabled={saving}
                  onPress={() => setPicked(isIn ? members.filter((each) => each !== thread) : [...members, thread])}
                  style={({ pressed }) => [styles.row, pressed && styles.pressed]}
                >
                  <View style={styles.lead}>
                    <BackendMark backend={session.backend} size={control.lead} />
                  </View>
                  <View style={styles.text}>
                    <Text numberOfLines={1}>{calledOf(session)}</Text>
                    <Text size="small" tone="fgMuted" numberOfLines={1}>
                      {folderName(session.folder)}
                    </Text>
                  </View>
                  {isIn && <Icon name="check" size={18} tone="accent" />}
                </Pressable>
              )
            })}
          </Island>
        )}
      </ScrollView>
      {problem !== null && (
        <Text size="secondary" tone={away ? 'warn' : 'danger'} accessibilityLiveRegion="polite" selectable>
          {problem}
        </Text>
      )}
      <Buttons>
        <Button kind="primary" label={saving ? 'Creating…' : 'Create group'} disabled={off} onPress={save} />
        <Button kind="quiet" label="Cancel" onPress={() => navigation.goBack()} />
      </Buttons>
    </Sheet>
  )
}

const useStyles = makeStyles(({ fills }) => ({
  // The rows run from edge to edge of the sheet they are in.
  sessions: { marginHorizontal: -space.xl },
  list: { paddingHorizontal: space.xl },
  row: { minHeight: control.tallRow, flexDirection: 'row', alignItems: 'center', gap: control.leadGap, paddingHorizontal: space.xl },
  pressed: { backgroundColor: fills.plain },
  lead: { width: control.lead, alignItems: 'center' },
  text: { flex: 1, minWidth: 0 }
}))
