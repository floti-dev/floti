import { useEffect } from 'react'
import { PixelRatio, View } from 'react-native'
import { PictureView } from '../../modules/pictures/src'
import { Icon } from '../components/Icon'
import { useStore } from '../hosts'
import { artifactLoaderOf } from '../native/pictures'
import type { Most } from '../pictures/box'
import type { HostRuntime } from '../runtime/types'
import { makeStyles, radius } from '../theme'
import type { KeptArtifact } from './artifacts'

/** How wide a picture is over how high, as a desktop draws it for the list. */
const SHAPE = 7 / 5

interface ArtifactPictureProps {
  host: HostRuntime
  artifact: string
  version: number
  kind: KeptArtifact['kind']
  /** Whether there may be a picture of that version. */
  drawn: boolean
  width: number
}

/** The picture of one version of an artifact, or a tile with the mark of its kind while there is none. */
export function ArtifactPicture({ host, artifact, version, kind, drawn, width }: ArtifactPictureProps) {
  const styles = useStyles()
  const loader = artifactLoaderOf(host)
  const most = mostOf(width)
  useEffect(() => (drawn ? loader.want({ artifact, version }, mostOf(width)) : undefined), [loader, artifact, version, drawn, width])
  const shown = useStore(loader.shown({ artifact, version }, most))
  return (
    <View style={[styles.box, { width, height: Math.round(width / SHAPE) }]}>
      {drawn && shown.state === 'shown' ? (
        <PictureView picture={shown.picture} fills style={styles.fill} />
      ) : (
        <Icon name={kind === 'markdown' ? 'file' : 'window'} size={24} tone="fgSubtle" />
      )}
    </View>
  )
}

/** Enough to fill the box, whatever the picture's own shape. */
function mostOf(width: number): Most {
  const across = Math.ceil(width * PixelRatio.get())
  return { width: 4 * across, height: 4 * across, pixels: 2 * across * across }
}

const useStyles = makeStyles(({ fills }) => ({
  box: { alignItems: 'center', justifyContent: 'center', overflow: 'hidden', borderRadius: radius.segment, backgroundColor: fills.plain },
  fill: { alignSelf: 'stretch', flex: 1 }
}))
