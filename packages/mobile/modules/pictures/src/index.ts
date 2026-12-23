import { requireNativeModule, requireNativeView } from 'expo'
import type { ComponentType } from 'react'
import type { ViewProps } from 'react-native'

/** A decoded picture. Its size is what it was decoded at. */
export interface Picture {
  readonly width: number
  readonly height: number
  /** Lets go of its memory. It is not drawn again. */
  release(): void
}

interface Pictures {
  /** Decodes a picture, no larger than `width` by `height` and `pixels` in all, in its own shape. */
  decode(bytes: Uint8Array, width: number, height: number, pixels: number): Promise<Picture>
  /**
   * The picture at `address` made ready to be sent: the right way up, its longest side at most `longest`, and
   * written anew as a PNG or a JPEG with nothing in it but its pixels. A copy of the app's own, as the camera's
   * is, is deleted then.
   */
  prepare(address: string, longest: number): Promise<{ readonly body: Uint8Array; readonly type: string }>
  /** Deletes the picture at `address`, where it is a copy of the app's own. */
  discard(address: string): Promise<void>
  /** Has the user choose photos in the system's own picker. Answers where each is, for as long as the app runs. */
  choose(most: number): Promise<string[]>
  /** Has the user take a picture. Null when they did not. */
  take(): Promise<string | null>
  /** Whether the clipboard holds a picture, without reading it. */
  canPaste(): boolean
  /** Where the clipboard's pictures are. */
  pasted(): Promise<string[]>
}

export const pictures: Pictures = requireNativeModule<Pictures>('FlotiPictures')

export interface PictureViewProps extends ViewProps {
  picture: Picture | null
  /** Fills the view and is cut to it, rather than shown whole within it. */
  fills?: boolean
}

export const PictureView: ComponentType<PictureViewProps> = requireNativeView<PictureViewProps>('FlotiPictures')
