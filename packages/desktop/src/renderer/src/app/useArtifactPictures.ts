import { useCallback, useRef, useState } from 'react'
import type { ArtifactPicture } from '@floti/core/types'
import type { DesktopBridge } from '../../../shared/ipc'
import { bridgeFor } from './bridge'

const asAddress = ({ contentType, body }: ArtifactPicture): string => {
  let bytes = ''
  // Not spread into one call: a picture has more bytes than a call takes arguments.
  for (const byte of body) bytes += String.fromCharCode(byte)
  return `data:${contentType};base64,${btoa(bytes)}`
}

const keyOf = (host: string, artifact: string, version: number): string => `${host}\u0000${artifact}\u0000${String(version)}`

/** The pictures of versions as addresses a page can draw, each read once it is wanted. */
export function useArtifactPictures(bridges: (host: string) => DesktopBridge = bridgeFor): {
  pictureOf: (host: string, artifact: string, version: number) => string | null
  want: (host: string, artifact: string, version: number) => void
} {
  const [pictures, setPictures] = useState<ReadonlyMap<string, string>>(new Map())
  const asked = useRef(new Set<string>())
  const want = useCallback(
    (host: string, artifact: string, version: number) => {
      const key = keyOf(host, artifact, version)
      if (asked.current.has(key)) return
      asked.current.add(key)
      bridges(host)
        .invoke('artifacts:picture', { artifact, version })
        .then(
          (picture) => {
            if (picture === null) asked.current.delete(key)
            else setPictures((before) => new Map(before).set(key, asAddress(picture)))
          },
          // Asked again the next time the tile comes into view.
          () => asked.current.delete(key)
        )
    },
    [bridges]
  )
  const pictureOf = useCallback(
    (host: string, artifact: string, version: number) => pictures.get(keyOf(host, artifact, version)) ?? null,
    [pictures]
  )
  return { pictureOf, want }
}
