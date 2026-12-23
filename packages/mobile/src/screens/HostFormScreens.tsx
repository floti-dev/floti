import { useState } from 'react'
import { View } from 'react-native'
import { Button } from '../components/Button'
import { Details } from '../components/Details'
import { Field } from '../components/Field'
import { HostForm, readDraft, TargetField } from '../components/HostForm'
import { PageBody } from '../components/Page'
import { PageHeader } from '../components/PageHeader'
import { Text } from '../components/Text'
import { useHostsNow, useHosts } from '../hosts'
import { targetOf } from '../hosts/address'
import type { PageProps } from '../navigation/types'
import { space } from '../theme'

export function AddHostByAddressScreen({ navigation }: PageProps<'AddHostByAddress'>) {
  const [draft, setDraft] = useState({ target: '', name: '' })
  const others = useHostsNow().map(({ host }) => host)
  const read = readDraft(draft, others)
  const connect = () => {
    if (!('error' in read)) navigation.navigate('Connecting', read)
  }
  return (
    <>
      <PageHeader title="Add a host" />
      <PageBody foot={<Button kind="primary" label="Connect" disabled={'error' in read} onPress={connect} />}>
        <TargetField draft={draft} others={others} onChange={setDraft} returnKey="done" onReturn={connect} />
      </PageBody>
    </>
  )
}

export function EditHostScreen({ navigation, route }: PageProps<'EditHost'>) {
  const { hostId } = route.params
  const hosts = useHosts()
  const all = useHostsNow().map(({ host }) => host)
  const host = all.find(({ id }) => id === hostId)
  const [draft, setDraft] = useState({ target: host?.address ? targetOf(host.address) : '', name: host?.name ?? '' })
  const [failure, setFailure] = useState<string | null>(null)
  const others = all.filter(({ id }) => id !== hostId)
  const byDoor = host?.door !== undefined
  const read = byDoor ? { name: draft.name.trim(), address: undefined } : readDraft(draft, others)
  const ready = !('error' in read) && read.name !== ''
  const save = () => {
    if (!ready) return
    hosts
      .change(hostId, read.name, read.address)
      .then(navigation.goBack, (error: unknown) => setFailure(error instanceof Error ? error.message : String(error)))
  }
  return (
    <>
      <PageHeader title="Edit host" detail={host?.name} />
      <PageBody foot={<Button kind="primary" label="Save" disabled={!ready} onPress={save} />}>
        {byDoor ? (
          <Field
            label="Name"
            value={draft.name}
            onChangeText={(name) => setDraft({ ...draft, name })}
            onSubmitEditing={save}
            autoCorrect={false}
            returnKeyType="done"
          />
        ) : (
          <HostForm draft={draft} others={others} onChange={setDraft} onDone={save} />
        )}
        {failure !== null && (
          <View style={{ gap: space.sm }}>
            <Text tone="danger">Couldn’t save the change</Text>
            <Details>{failure}</Details>
          </View>
        )}
      </PageBody>
    </>
  )
}
