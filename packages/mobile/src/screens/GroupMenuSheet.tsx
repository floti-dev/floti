import { type ReactNode, useState } from 'react'
import { View } from 'react-native'
import { Button, Buttons } from '../components/Button'
import { Field } from '../components/Field'
import { MenuItem } from '../components/MenuItem'
import { Sheet } from '../components/Sheet'
import { Text } from '../components/Text'
import { useHost, useHostDetails, useHostState, useStore } from '../hosts'
import { addToGroup, isInGroup, joinable } from '../hosts/groups'
import { whyAway, whyFailed } from '../launch/reasons'
import { groupUnder } from '../navigation/ended'
import type { PageProps } from '../navigation/types'
import { useLatest } from '../session/since'
import { SessionPicker } from './SessionPicker'

/** What can be done with a group, from its row in the list or its pages. Removing it ends no session. */
export function GroupMenuSheet({ navigation, route }: PageProps<'GroupMenu'>) {
  const { hostId, group: id } = route.params
  const runtime = useHost(hostId)
  const host = useHostDetails(runtime)
  if (!runtime || !host) {
    return (
      <Sheet title="This computer was removed">
        <Buttons>
          <Button label="Close" onPress={() => navigation.goBack()} />
        </Buttons>
      </Sheet>
    )
  }
  return (
    <Menu
      runtime={runtime}
      host={host}
      id={id}
      onDone={() => {
        if (navigation.isFocused()) navigation.goBack()
      }}
      // Its pages go with it, where they are what is under the sheet.
      onRemoved={() => {
        if (navigation.isFocused()) navigation.pop(groupUnder(navigation.getState().routes, hostId) === id ? 2 : 1)
      }}
    />
  )
}

interface MenuProps {
  runtime: NonNullable<ReturnType<typeof useHost>>
  host: NonNullable<ReturnType<typeof useHostDetails>>
  id: string
  onDone: () => void
  onRemoved: () => void
}

function Menu({ runtime, host, id, onDone, onRemoved }: MenuProps) {
  const now = useStore(runtime.panels).groups?.find((group) => group.id === id) ?? null
  const group = useLatest(now)
  const state = useHostState(runtime)
  const [name, setName] = useState<string | null>(null)
  const [adding, setAdding] = useState(false)
  const [asking, setAsking] = useState(false)
  const [refusal, setRefusal] = useState<string | null>(null)
  if (!group) {
    return (
      <Sheet title="This group was removed">
        <Buttons>
          <Button label="Close" onPress={onDone} />
        </Buttons>
      </Sheet>
    )
  }
  const away = state && whyAway(state, host)
  const off = asking || now === null || away !== null
  const ask = (asked: Promise<unknown>, done: () => void) => {
    setAsking(true)
    setRefusal(null)
    asked.then(done, (error: unknown) => {
      setAsking(false)
      setRefusal(whyFailed(error, host))
    })
  }
  const problem = away ?? refusal ?? (now === null && !asking ? 'This group was removed.' : null)
  const says = problem !== null && (
    <Text size="secondary" tone={refusal !== null && away === null ? 'danger' : 'warn'} accessibilityLiveRegion="polite" selectable>
      {problem}
    </Text>
  )
  if (adding) {
    return <AddSessions runtime={runtime} group={group} off={off} asking={asking} says={says} onAdd={(add) => ask(add(), onDone)} onBack={() => setAdding(false)} />
  }
  if (name === null) {
    return (
      <Sheet title={group.name}>
        <View>
          <MenuItem icon="plus" label="Add sessions" off={off} onPress={() => setAdding(true)} />
          <MenuItem icon="pencil" label="Rename" off={off} onPress={() => setName(group.name)} />
          <MenuItem
            icon="trash"
            label="Remove group"
            tone="danger"
            off={off}
            onPress={() => ask(runtime.request('groups:remove', { group: id }), onRemoved)}
          />
        </View>
        {says}
      </Sheet>
    )
  }
  const save = () => {
    if (off || name.trim() === '') return
    if (name.trim() === group.name) return onDone()
    ask(runtime.request('groups:rename', { group: id, name: name.trim() }), onDone)
  }
  return (
    <Sheet title="Rename group">
      <Field
        label="Name"
        value={name}
        onChangeText={setName}
        // As the session's: the sheet is already up.
        autoFocus
        selectTextOnFocus
        returnKeyType="done"
        submitBehavior="submit"
        onSubmitEditing={save}
      />
      {says}
      <Buttons>
        <Button kind="primary" label={asking ? 'Saving…' : 'Save'} disabled={off || name.trim() === ''} onPress={save} />
        <Button kind="quiet" label="Cancel" onPress={onDone} />
      </Buttons>
    </Sheet>
  )
}

interface AddSessionsProps {
  runtime: MenuProps['runtime']
  group: { readonly id: string; readonly name: string }
  off: boolean
  asking: boolean
  /** Why nothing can be added, or was. */
  says: ReactNode
  onAdd: (add: () => Promise<void>) => void
  onBack: () => void
}

/** The sessions that are not in the group yet, to put in it in the order they are picked. */
function AddSessions({ runtime, group, off, asking, says, onAdd, onBack }: AddSessionsProps) {
  const panels = useStore(runtime.panels)
  const sessions = joinable(useStore(runtime.sessions).list).filter(({ thread }) => !isInGroup(panels, group.id, thread))
  const [picked, setPicked] = useState<readonly string[]>([])
  const members = picked.filter((thread) => sessions.some((each) => each.thread === thread))
  const add = async () => {
    // One after another, so they stand in the order they were picked.
    for (const session of members) await addToGroup(runtime, group.id, session)
  }
  return (
    <Sheet title="Add sessions" detail={group.name} onBack={onBack}>
      <SessionPicker sessions={sessions} picked={members} off={asking} onPick={setPicked} />
      {says}
      <Buttons>
        <Button kind="primary" label={asking ? 'Adding…' : 'Add'} disabled={off || members.length === 0} onPress={() => onAdd(add)} />
      </Buttons>
    </Sheet>
  )
}
