import { useState } from 'react'
import { Button } from '../components/Button'
import { HostForm, readDraft } from '../components/HostForm'
import { KeyInstall } from '../components/KeyInstall'
import { PageBody } from '../components/Page'
import { PageHeader } from '../components/PageHeader'
import { Text } from '../components/Text'
import { useHostsNow, useHosts } from '../hosts'
import { targetOf } from '../hosts/address'
import type { PageProps } from '../navigation/types'

export function AddHostScreen({ navigation }: PageProps<'AddHost'>) {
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
        <HostForm draft={draft} others={others} onChange={setDraft} onDone={connect} />
        <KeyInstall />
      </PageBody>
    </>
  )
}

export function EditHostScreen({ navigation, route }: PageProps<'EditHost'>) {
  const { hostId } = route.params
  const hosts = useHosts()
  const all = useHostsNow().map(({ host }) => host)
  const host = all.find(({ id }) => id === hostId)
  const [draft, setDraft] = useState({ target: host ? targetOf(host.address) : '', name: host?.name ?? '' })
  const [failure, setFailure] = useState<string | null>(null)
  const others = all.filter(({ id }) => id !== hostId)
  const read = readDraft(draft, others)
  const save = () => {
    if ('error' in read) return
    hosts
      .change(hostId, read.name, read.address)
      .then(navigation.goBack, (error: unknown) => setFailure(error instanceof Error ? error.message : String(error)))
  }
  return (
    <>
      <PageHeader title="Edit host" detail={host?.name} />
      <PageBody foot={<Button kind="primary" label="Save" disabled={'error' in read} onPress={save} />}>
        <HostForm draft={draft} others={others} onChange={setDraft} onDone={save} />
        <Text size="small" tone="fgSubtle">
          Its keys stay pinned. To use this entry for another computer, remove the host and add that one.
        </Text>
        {failure !== null && (
          <Text size="small" tone="danger">
            {`The change was not saved: ${failure}`}
          </Text>
        )}
      </PageBody>
    </>
  )
}
