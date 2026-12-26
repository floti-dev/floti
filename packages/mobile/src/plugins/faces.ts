import { Asset } from 'expo-asset'
import { File } from 'expo-file-system'
import sans400 from '@expo-google-fonts/geist/400Regular/Geist_400Regular.ttf'
import sans500 from '@expo-google-fonts/geist/500Medium/Geist_500Medium.ttf'
import sans600 from '@expo-google-fonts/geist/600SemiBold/Geist_600SemiBold.ttf'
import mono400 from '@expo-google-fonts/geist-mono/400Regular/GeistMono_400Regular.ttf'
import mono500 from '@expo-google-fonts/geist-mono/500Medium/GeistMono_500Medium.ttf'
import type { FaceName } from './serve'

const FILES: Readonly<Record<FaceName, number>> = {
  'geist-400.ttf': sans400,
  'geist-500.ttf': sans500,
  'geist-600.ttf': sans600,
  'geist-mono-400.ttf': mono400,
  'geist-mono-500.ttf': mono500
}

const held = new Map<FaceName, Promise<Uint8Array>>()

/** The app's own font files, for a plugin's page. Each is read once. */
export function readFace(name: FaceName): Promise<Uint8Array> {
  let face = held.get(name)
  if (!face) {
    face = bytesOf(FILES[name])
    held.set(name, face)
    // One that could not be read is read again for the next page.
    face.catch(() => held.delete(name))
  }
  return face
}

async function bytesOf(file: number): Promise<Uint8Array> {
  const asset = await Asset.fromModule(file).downloadAsync()
  if (asset.localUri === null) throw new Error(`The app has no ${asset.name}`)
  return new File(asset.localUri).bytes()
}
