import { useEffect, useState } from 'react'
import { Pressable, StyleSheet, View } from 'react-native'
import { pluginPages } from '../../modules/plugin-page/src'
import { Button } from '../components/Button'
import { Empty } from '../components/Empty'
import { Icon } from '../components/Icon'
import { Loading } from '../components/Loading'
import { Foot } from '../components/Page'
import { PageHeader } from '../components/PageHeader'
import { Text } from '../components/Text'
import { useHostDetails, useHostState, useStore } from '../hosts'
import { whyFailed } from '../launch/reasons'
import { type PageProps, useAppNavigation } from '../navigation/types'
import { type Host, type HostState, RequestFailed } from '../runtime/types'
import { Away } from '../session/Away'
import { makeStyles } from '../theme'
import { useArtifactList, useArtifactShares, useHostArtifacts } from '.'
import { ArtifactView, type ViewState } from './ArtifactView'
import type { HostArtifacts } from './artifacts'
import type { KeptVersion } from './files'
import { PageLoad } from './load'
import { isPublic } from './sharing'
import { useAskForChanges } from './useAskForChanges'

/** One artifact, whole, under Floti's header. */
export function ArtifactScreen({ route }: PageProps<'Artifact'>) {
  const { hostId, artifact, version } = route.params
  const of = useHostArtifacts(hostId)
  const host = useHostDetails(of?.host ?? null)
  const state = useHostState(of?.host ?? null)
  if (!of || !host || !state) {
    return (
      <>
        <PageHeader title="Artifact" />
        <Empty title="This computer was removed" />
      </>
    )
  }
  return <OnHost key={`${hostId}/${artifact}`} of={of} host={host} state={state} artifact={artifact} version={version} />
}

interface OnHostProps {
  of: HostArtifacts
  host: Host
  state: HostState
  artifact: string
  /** The one chosen, or the newest. */
  version: number | undefined
}

function OnHost({ of, host, state, artifact, version }: OnHostProps) {
  const styles = useStyles()
  const { artifacts, current } = useArtifactList(of)
  const kept = artifacts?.find(({ id }) => id === artifact) ?? null
  const open = isPublic(useArtifactShares(of), artifact)
  const navigation = useAppNavigation()
  const askForChanges = useAskForChanges(of.host)
  const [whole, setWhole] = useState(false)
  const shown = version ?? kept?.version ?? null
  const online = state.state === 'online'
  return (
    <View style={styles.page}>
      <PageHeader
        title={kept?.title ?? 'Artifact'}
        detail={
          shown !== null &&
          !(current && !kept) && (
            <View style={styles.detail}>
              <Version hostId={host.id} artifact={artifact} shown={shown} />
              {open && <Public />}
            </View>
          )
        }
      >
        {kept && (
          <View>
            <Button small kind="quiet" icon="share" label="Share" onPress={() => navigation.navigate('ArtifactShare', { hostId: host.id, artifact })} />
          </View>
        )}
      </PageHeader>
      {!online && (
        <Away
          host={host}
          state={state}
          asOf={null}
          note={whole ? 'This page is the copy on your phone.' : null}
          onRetry={() => of.host.retry()}
        />
      )}
      {current && !kept ? (
        <Empty title="This artifact was deleted" />
      ) : shown === null ? (
        online ? <Loading /> : <View style={styles.page} />
      ) : (
        <ArtifactBody key={shown} of={of} host={host} state={state} artifact={artifact} version={shown} onWhole={setWhole} />
      )}
      {kept && (
        <Foot>
          <Button kind="primary" label="Ask for changes" onPress={() => askForChanges(kept)} />
        </Foot>
      )}
    </View>
  )
}

/** That anybody who has its link can open an artifact. */
export const Public = () => (
  <Text size="meta" tone="warn">
    Public
  </Text>
)

/** Which version is shown, which opens the others. */
function Version({ hostId, artifact, shown }: { hostId: string; artifact: string; shown: number }) {
  const styles = useStyles()
  const navigation = useAppNavigation()
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={`Version ${shown}, choose another`}
      onPress={() => navigation.navigate('ArtifactVersions', { hostId, artifact, shown })}
      hitSlop={{ top: 4, bottom: 14, left: 8, right: 8 }}
      style={styles.version}
    >
      {({ pressed }) => (
        <>
          <Text size="meta" tone={pressed ? 'fg' : 'fgMuted'}>{`Version ${shown}`}</Text>
          <Icon name="collapse" size={14} tone={pressed ? 'fg' : 'fgMuted'} />
        </>
      )}
    </Pressable>
  )
}

interface ArtifactBodyProps {
  of: HostArtifacts
  host: Host
  state: HostState
  artifact: string
  version: number
  /** Told whether the page is shown with all it is made of. It is to be the same function each time. */
  onWhole: (whole: boolean) => void
}

/** One version's page, once what it is made of is known. */
export function ArtifactBody({ of, host, state, artifact, version, onWhole }: ArtifactBodyProps) {
  const styles = useStyles()
  const begin = () => new PageLoad(of.host, of.pages, artifact, version)
  const [{ turn, load }, setTurn] = useState(() => ({ turn: 0, load: begin() }))
  const missing = useStore(load.missing)
  const [files, setFiles] = useState<KeptVersion | null>(null)
  const [failure, setFailure] = useState<{ away: boolean; why: string } | null>(null)
  const [view, setView] = useState<ViewState>('loading')
  const reload = () => {
    setFailure(null)
    setView('loading')
    setFiles(null)
    setTurn({ turn: turn + 1, load: begin() })
  }
  useEffect(() => {
    let left = false
    load.open().then(
      (opened) => {
        if (!left) setFiles(opened)
      },
      (error: unknown) => {
        if (!left) setFailure({ away: error instanceof RequestFailed && error.kind === 'offline', why: whyFailed(error, of.host.host.get()) })
      }
    )
    return () => {
      left = true
    }
  }, [load, of])
  const whole = view === 'shown' && missing === null
  useEffect(() => onWhole(whole), [onWhole, whole])
  if (load.isDue(state)) reload()
  if (!pluginPages.supported) {
    return <Empty title="This phone can’t show artifacts">Update Android System WebView, then reopen Floti.</Empty>
  }
  if (failure?.away) {
    return <Empty title="This page isn’t on your phone yet">{`${host.name} is not connected.`}</Empty>
  }
  if (failure || view === 'notLoaded' || view === 'ended') {
    return (
      <Empty
        title={view === 'ended' ? 'This page stopped' : 'This page didn’t load'}
        {...(failure && { children: failure.why })}
        action={<Button small icon="refresh" label="Reload" onPress={reload} />}
      />
    )
  }
  return (
    <View style={styles.page}>
      {files && (
        <ArtifactView
          key={turn}
          hostId={host.id}
          artifact={artifact}
          files={files}
          load={load}
          onState={setView}
        />
      )}
      {view === 'loading' && (
        <View pointerEvents="none" style={StyleSheet.absoluteFill}>
          <Loading />
        </View>
      )}
    </View>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  page: { flex: 1, backgroundColor: colors.bg },
  detail: { flexDirection: 'row', alignItems: 'center', gap: 10 },
  version: { flexDirection: 'row', alignItems: 'center', alignSelf: 'flex-start', gap: 6 }
}))
