import { useCallback, useEffect, useState, useSyncExternalStore, type JSX } from 'react'
import { boxOf, type Attachment, type PictureOf } from '@floti/core/chat'
import { cn } from '../../lib/cn'
import { IconButton } from '../IconButton'
import { BackIcon, CloseIcon, ForwardIcon } from '../icons'
import { Overlay } from '../Overlay'
import { useChatWorld } from './context'
import type { DrawnPicture } from './types'

const BOX = 'grid shrink-0 place-items-center overflow-hidden rounded-field bg-fill-faint'
const nameOf = (index: number, of: number): string => `Picture ${String(index + 1)} of ${String(of)}`

/** The pictures of something in the chat, in a row under it. One that is pressed opens large. */
export function Thumbs({ pictures, atEnd }: { pictures: readonly PictureOf[]; atEnd: boolean }): JSX.Element {
  const [open, setOpen] = useState<number | null>(null)
  return (
    <div className={cn('flex gap-2 overflow-x-auto', atEnd && 'justify-end-safe')}>
      {pictures.map((picture, index) => (
        <button
          key={`${picture.blockId} ${String(picture.index)}`}
          type="button"
          aria-label={nameOf(index, pictures.length)}
          onClick={() => setOpen(index)}
          style={boxOf(picture)}
          className={BOX}
        >
          <Shown picture={picture} whole={false} className="size-full object-cover" />
        </button>
      ))}
      {open !== null && <Large pictures={pictures} at={open} onAt={setOpen} />}
    </div>
  )
}

function Shown({ picture, whole, className }: { picture: PictureOf; whole: boolean; className: string }): JSX.Element {
  const { pictures } = useChatWorld()
  const store = pictures.shown(picture, whole)
  const shown = useSyncExternalStore(store.subscribe, store.get)
  useEffect(() => pictures.want(picture, whole), [pictures, picture, whole])
  if (shown.state === 'shown') return <img src={shown.picture.url} alt="" draggable={false} className={className} />
  return <span className="px-2 text-center text-meta text-fg-muted">{shown.state === 'refused' ? shown.reason : 'Loading…'}</span>
}

function Large({ pictures, at, onAt }: { pictures: readonly PictureOf[]; at: number; onAt: (at: number | null) => void }): JSX.Element | null {
  const close = useCallback(() => onAt(null), [onAt])
  const count = pictures.length
  const to = (index: number): void => {
    if (index >= 0 && index < count) onAt(index)
  }
  const picture = pictures[at]
  if (picture === undefined) return null
  return (
    <Overlay
      aria-label={nameOf(at, count)}
      className="w-fit max-w-[min(1200px,92vw)] min-w-[320px]"
      onDismiss={close}
      onKeyDown={({ key }) => {
        if (key === 'ArrowLeft') to(at - 1)
        else if (key === 'ArrowRight') to(at + 1)
      }}
    >
      <div className="flex h-11 items-center gap-1 pr-2 pl-4">
        <span className="flex-1 text-secondary text-fg-muted">{nameOf(at, count)}</span>
        {count > 1 && (
          <>
            <IconButton label="Previous picture" size="sm" disabled={at === 0} onClick={() => to(at - 1)}>
              <BackIcon width={14} height={14} />
            </IconButton>
            <IconButton label="Next picture" size="sm" disabled={at === count - 1} onClick={() => to(at + 1)}>
              <ForwardIcon width={14} height={14} />
            </IconButton>
          </>
        )}
        <IconButton autoFocus label="Close" size="sm" onClick={close}>
          <CloseIcon width={14} height={14} />
        </IconButton>
      </div>
      <div className="grid min-h-[160px] place-items-center px-4 pb-4">
        <Shown key={`${picture.blockId} ${String(picture.index)}`} picture={picture} whole className="max-h-[78vh] max-w-full rounded-raised object-contain" />
      </div>
    </Overlay>
  )
}

/** A picture that is here, on its way to the session: in a box of its own shape, or a small square one. */
export function Attached({ picture: { thumb }, index, of, onRemove }: { picture: Attachment; index: number; of: number; onRemove?: (() => void) | undefined }): JSX.Element {
  const drawn = useSyncExternalStore(thumb.subscribe, thumb.get) as DrawnPicture | null
  const size = onRemove === undefined ? boxOf(drawn ?? {}) : { width: 72, height: 72 }
  return (
    <div role="group" aria-label={nameOf(index, of)} style={size} className={cn(BOX, 'relative')}>
      {drawn === null ? <span className="text-meta text-fg-muted">Loading…</span> : <img src={drawn.url} alt="" draggable={false} className="size-full object-cover" />}
      {onRemove !== undefined && (
        <IconButton label={`Remove picture ${String(index + 1)}`} size="row" className="absolute top-1 right-1 bg-surface-raised hover:bg-surface-raised" onClick={onRemove}>
          <CloseIcon width={12} height={12} />
        </IconButton>
      )}
    </div>
  )
}
