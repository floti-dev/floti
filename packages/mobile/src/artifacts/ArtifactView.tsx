import { useRef, useState } from 'react'
import { Platform, StyleSheet } from 'react-native'
import { type PluginPageHandle, PluginPageView } from '../../modules/plugin-page/src'
import { fileOf, refusal } from '../plugins/serve'
import type { HostId } from '../runtime/types'
import { addressOf, artifactOrigin } from './address'
import type { ArtifactPages, KeptVersion } from './files'
import { frameFor } from './frame'

export type ViewState = 'loading' | 'shown' | 'notLoaded' | 'ended'

interface ArtifactViewProps {
  hostId: HostId
  artifact: string
  version: number
  files: KeptVersion
  pages: ArtifactPages
  onState: (state: ViewState) => void
}

/** One version of an artifact, from its first request to its end. Another version is another of these. */
export function ArtifactView({ hostId, artifact, version, files, pages, onState }: ArtifactViewProps) {
  const view = useRef<PluginPageHandle>(null)
  const [page] = useState(() => {
    const os = Platform.OS === 'ios' ? 'ios' : 'android'
    const origin = artifactOrigin(os, hostId, artifact)
    return { ...frameFor(os, addressOf(origin, files.entry)), origin, headers: files.headers }
  })
  const answer = async (id: number, asked: string) => {
    const served = await pages.read(artifact, version, asked).catch(() => refusal(500, 'Floti could not read this file'))
    if (served.status !== 200 && fileOf(asked) === files.entry) onState('notLoaded')
    await view.current?.answer(id, served.status, served.contentType, served.body)
  }
  return (
    <PluginPageView
      ref={view}
      style={StyleSheet.absoluteFill}
      page={page}
      onAsked={({ nativeEvent: { id, path } }) => void answer(id, path).catch(() => {})}
      onSaid={({ nativeEvent: { id } }) => {
        // All the app's own page says is that the artifact's has loaded.
        view.current?.take(id).catch(() => {})
        onState('shown')
      }}
      onStopped={() => onState('ended')}
    />
  )
}
