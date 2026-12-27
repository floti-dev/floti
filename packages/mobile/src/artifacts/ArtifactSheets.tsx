import { useEffect, useState } from 'react'
import { Button } from '../components/Button'
import { Sheet } from '../components/Sheet'
import { Spinner } from '../components/Spinner'
import { Text } from '../components/Text'
import { useHostFacts, useStore } from '../hosts'
import { agoOf } from '../history/past'
import { Options } from '../launch/Options'
import { whyFailed } from '../launch/reasons'
import type { PageProps } from '../navigation/types'
import type { ArtifactVersion } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { useArtifactList, useHostArtifacts } from '.'
import { type Order, order, ORDERS } from './list'

/** The versions of an artifact, the newest first. */
export function ArtifactVersionsSheet({ navigation, route }: PageProps<'ArtifactVersions'>) {
  const { hostId, artifact, shown, page } = route.params
  const of = useHostArtifacts(hostId)
  const newest = useArtifactList(of).artifacts?.find(({ id }) => id === artifact)?.version
  const names = useHostFacts(of?.host ?? null)?.backends
  const [versions, setVersions] = useState<readonly ArtifactVersion[] | null>(null)
  const [failure, setFailure] = useState<string | null>(null)
  const [turn, setTurn] = useState(0)
  useEffect(() => {
    if (!of) return
    let open = true
    of.host.request('artifacts:versions', { artifact }).then(
      (answer) => {
        if (open) setVersions(answer.versions)
      },
      (error: unknown) => {
        if (open) setFailure(whyFailed(error, of.host.host.get()))
      }
    )
    return () => {
      open = false
    }
  }, [of, artifact, turn, newest])
  const now = Date.now()
  const ahead = of?.host.ahead() ?? 0
  return (
    <Sheet title="Versions">
      {versions ? (
        <Options
          options={versions.map(({ number, backend, sessionTitle, madeAt }) => ({
            value: number,
            name: `Version ${number}`,
            detail: [names?.find(({ id }) => id === backend)?.name ?? backend, sessionTitle, agoOf(Date.parse(madeAt) + ahead, now)]
              .filter(Boolean)
              .join(' · '),
            backend
          }))}
          chosen={shown}
          // The newest is followed: the next one shows once it is there.
          onChoose={(chosen) => {
            const version = chosen === versions[0]?.number ? undefined : chosen
            if (page) navigation.popTo('Session', { hostId, ...page, version })
            else navigation.popTo('Artifact', { hostId, artifact, version })
          }}
        />
      ) : failure !== null ? (
        <>
          <Text size="secondary" tone="danger" accessibilityLiveRegion="polite">
            {failure}
          </Text>
          <Button
            small
            label="Try again"
            onPress={() => {
              setFailure(null)
              setTurn(turn + 1)
            }}
          />
        </>
      ) : (
        <Spinner />
      )}
    </Sheet>
  )
}

/** The order of the artifacts. */
export function ArtifactOrderSheet({ navigation }: PageProps<'ArtifactOrder'>) {
  const chosen = useStore(order)
  return (
    <Sheet title="Order">
      <Options
        options={(Object.keys(ORDERS) as Order[]).map((value) => ({ value, name: ORDERS[value] }))}
        chosen={chosen}
        onChoose={(value) => {
          order.set(value)
          navigation.goBack()
        }}
      />
    </Sheet>
  )
}
