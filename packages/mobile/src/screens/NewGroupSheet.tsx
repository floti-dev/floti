import { useState } from 'react'
import { Button, Buttons } from '../components/Button'
import { Field } from '../components/Field'
import { Segments } from '../components/Segments'
import { Sheet } from '../components/Sheet'
import { Text } from '../components/Text'
import { useHosts, useHostsNow } from '../hosts'
import { joinable } from '../hosts/groups'
import { isLive } from '../hosts/home'
import { whyAway, whyFailed } from '../launch/reasons'
import type { PageProps } from '../navigation/types'
import { SessionPicker } from './SessionPicker'

/** Makes a group: its name, and the sessions in it from the start, in the order they are picked. */
export function NewGroupSheet({ navigation, route }: PageProps<'NewGroup'>) {
  const hosts = useHosts()
  const able = useHostsNow().filter(({ panels }) => panels.groups !== null)
  const [chosen, setChosen] = useState<string | null>(route.params?.hostId ?? null)
  const on = able.find(({ host }) => host.id === chosen) ?? able.find(isLive) ?? able[0]
  const [name, setName] = useState('')
  const [picked, setPicked] = useState<readonly string[]>(route.params ? [route.params.session] : [])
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
  const sessions = joinable(on.sessions.list)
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
      <SessionPicker sessions={sessions} picked={members} off={saving} onPick={setPicked} />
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
