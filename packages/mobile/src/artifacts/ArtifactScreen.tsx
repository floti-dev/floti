import { useEffect, useState } from 'react'
import { Pressable, StyleSheet, View } from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { pluginPages } from '../../modules/plugin-page/src'
import { Button } from '../components/Button'
import { Empty } from '../components/Empty'
import { Icon } from '../components/Icon'
import { IconButton } from '../components/IconButton'
import { Loading } from '../components/Loading'
import { PageHeader } from '../components/PageHeader'
import { Text } from '../components/Text'
import { useHostDetails, useHostState, useStore } from '../hosts'
import { whyFailed } from '../launch/reasons'
import { type PageProps, type RootParams, useAppNavigation } from '../navigation/types'
import { type Host, type HostState, RequestFailed } from '../runtime/types'
import { Away } from '../session/Away'
import { Pinned } from '../session/Pager'
import { control, makeStyles, space } from '../theme'
import { useArtifactList, useArtifactShares, useHostArtifacts } from '.'
import { ArtifactView, type ViewState } from './ArtifactView'
import type { HostArtifacts } from './artifacts'
import type { KeptVersion } from './files'
import { PageLoad } from './load'
import { isPublic } from './sharing'
import { useAskForChanges } from './useAskForChanges'

/** One artifact whose session has no pages now. */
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
  const { bottom } = useSafeAreaInsets()
  const { artifacts, current } = useArtifactList(of)
  const kept = artifacts?.find(({ id }) => id === artifact) ?? null
  const askForChanges = useAskForChanges(of.host)
  return (
    <View style={styles.page}>
      <ArtifactPageParts
        of={of}
        host={host}
        state={state}
        artifact={artifact}
        title={kept?.title ?? 'Artifact'}
        detail={kept && [kept.sessionTitle, 'Artifact'].filter(Boolean).join(' · ')}
        shown={version ?? kept?.version ?? null}
        gone={current && !kept}
        onVersions={(shown) => ({ hostId: host.id, artifact, shown })}
        onAskForChanges={kept && (() => askForChanges(kept))}
      />
      <View style={{ height: bottom }} />
    </View>
  )
}

interface ArtifactPagePartsProps {
  of: HostArtifacts
  host: Host
  state: HostState
  artifact: string
  title: string
  /** Whose it is, under its title. */
  detail: string | null
  /** The version on show, or null while none is known. */
  shown: number | null
  /** It was deleted. */
  gone: boolean
  /** Where its versions are chosen from. */
  onVersions: (shown: number) => RootParams['ArtifactVersions']
  /** Null where there is nobody to ask. */
  onAskForChanges: (() => void) | null
}

/** An artifact's page, by itself and among those of a session: its header, its version with what can be done with it, and the page itself. */
export function ArtifactPageParts({ of, host, state, artifact, title, detail, shown, gone, onVersions, onAskForChanges }: ArtifactPagePartsProps) {
  const styles = useStyles()
  const navigation = useAppNavigation()
  const open = isPublic(useArtifactShares(of), artifact)
  const [whole, setWhole] = useState(false)
  const online = state.state === 'online'
  return (
    <>
      <Pinned style={styles.head}>
        <PageHeader title={title} detail={detail} />
        {shown !== null && !gone && (
          <View style={styles.bar}>
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={`Version ${shown}, choose another`}
              onPress={() => navigation.navigate('ArtifactVersions', onVersions(shown))}
              style={styles.version}
            >
              {({ pressed }) => (
                <>
                  <Icon name="history" size={16} tone={pressed ? 'fg' : 'fgMuted'} />
                  <Text size="secondary" tone={pressed ? 'fg' : 'soft'}>{`Version ${shown}`}</Text>
                  <Icon name="collapse" size={14} tone={pressed ? 'fg' : 'fgMuted'} />
                </>
              )}
            </Pressable>
            {open && (
              <Text size="meta" tone="warn">
                Public
              </Text>
            )}
            <View style={styles.room} />
            <IconButton icon="share" label="Share" onPress={() => navigation.navigate('ArtifactShare', { hostId: host.id, artifact })} />
            {onAskForChanges && (
              // A small button stands at the top of a row.
              <View>
                <Button small kind="quiet" icon="pencil" label="Ask for changes" onPress={onAskForChanges} />
              </View>
            )}
          </View>
        )}
      </Pinned>
      {!online && (
        <Away
          host={host}
          state={state}
          asOf={null}
          note={whole ? 'This page is the copy on your phone.' : null}
          onRetry={() => of.host.retry()}
        />
      )}
      <View style={styles.page}>
        {gone ? (
          <Empty title="This artifact was deleted" />
        ) : shown === null ? (
          online && <Loading />
        ) : (
          <ArtifactBody key={shown} of={of} host={host} state={state} artifact={artifact} version={shown} onWhole={setWhole} />
        )}
      </View>
    </>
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
function ArtifactBody({ of, host, state, artifact, version, onWhole }: ArtifactBodyProps) {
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
  // The line between two pages ends under it.
  head: { backgroundColor: colors.bg },
  bar: { minHeight: control.touch, flexDirection: 'row', alignItems: 'center', gap: space.sm, paddingLeft: space.xl, paddingRight: space.xs },
  room: { flex: 1 },
  version: { minHeight: control.touch, flexDirection: 'row', alignItems: 'center', gap: space.sm }
}))
