import { useEffect, useRef, useState, useSyncExternalStore, type JSX, type RefObject } from 'react'
import { createPortal } from 'react-dom'
import { downloadedOf, downloadSize, type TalkHeard } from '@floti/core/speech'
import { cn } from '../../lib/cn'
import { isHTMLElement, useOwnWindow } from '../../lib/ownWindow'
import { usePopup } from '../../lib/popup'
import { Button } from '../Button'
import { IconButton, iconButtonClass } from '../IconButton'
import { CloseIcon, MicIcon } from '../icons'
import type { TalkView } from './types'

export interface TalkPartProps {
  talk: TalkView
  /** `md` in a message box, `sm` in a panel's header. */
  size: 'md' | 'sm'
}

/**
 * What is beside the microphone while Floti listens and writes: the cross that
 * throws it away, how loud it is, and in a message box for how long. In a
 * place too narrow for them the cross is left.
 */
export function TalkWave({ talk, size }: TalkPartProps): JSX.Element | null {
  if (talk.doing === 'rest') return null
  const isBox = size === 'md'
  const isWriting = talk.doing === 'writing'
  return (
    <div data-talk={talk.doing} className={cn('flex shrink-0 items-center', isBox ? 'h-8 gap-2 @[420px]:pr-2.5' : 'gap-1 @[480px]:pr-1.5')}>
      <span role="status" className="sr-only">
        {isWriting ? 'Writing' : 'Listening'}
      </span>
      <IconButton label="Discard" title="Discard  Esc" size={size} onMouseDown={(event) => event.preventDefault()} onClick={talk.acts.onDiscard}>
        <CloseIcon width={isBox ? 16 : 14} height={isBox ? 16 : 14} />
      </IconButton>
      <Heard talk={talk} isBox={isBox} isWriting={isWriting} />
    </div>
  )
}

function Heard({ talk, isBox, isWriting }: { talk: TalkView; isBox: boolean; isWriting: boolean }): JSX.Element {
  const { levels, seconds } = useSyncExternalStore(talk.heard.subscribe, talk.heard.get)
  return (
    <>
      <span className={cn('hidden', isBox ? '@[420px]:block' : '@[480px]:block')}>
        <Wave levels={levels} bars={isBox ? 28 : 14} height={isBox ? 20 : 18} still={isWriting} />
      </span>
      {isBox && (
        // Its place stays, so nothing moves when the talking ends.
        <span className={cn('hidden min-w-8 text-right font-mono text-meta text-fg-muted tabular-nums @[420px]:block', isWriting && 'invisible')}>
          {Math.floor(seconds / 60)}:{String(Math.floor(seconds) % 60).padStart(2, '0')}
        </span>
      )}
    </>
  )
}

/** How loud it was, the latest at the right, or `still`, a line of dots. */
function Wave({ levels, bars, height, still }: { levels: TalkHeard['levels']; bars: number; height: number; still: boolean }): JSX.Element {
  const width = bars * 4 - 2
  const shown = levels.slice(-bars)
  return (
    <svg viewBox={`0 0 ${String(width)} ${String(height)}`} width={width} height={height} aria-hidden className={still ? 'text-fg-subtle' : 'text-fg'}>
      {Array.from({ length: bars }, (_, at) => {
        const loud = shown[at - bars + shown.length] ?? 0
        const tall = still ? 2 : Math.max(2, Math.round(loud * height))
        return <rect key={at} x={at * 4} y={(height - tall) / 2} width="2" height={tall} rx="1" fill="currentColor" opacity={still ? 1 : Math.min(1, 0.28 + (at / bars) * 1.1)} />
      })}
    </svg>
  )
}

/** The microphone: held to talk, or pressed once to start and once to stop. */
export function TalkMic({ talk, size }: TalkPartProps): JSX.Element {
  const { doing, download, says, acts } = talk
  const isBox = size === 'md'
  const isOn = doing === 'listening'
  const ref = useRef<HTMLButtonElement>(null)
  const isHeld = useRef(false)
  const letGo = (): void => {
    if (!isHeld.current) return
    isHeld.current = false
    acts.onRelease()
  }
  return (
    <>
      <button
        ref={ref}
        type="button"
        aria-label="Talk"
        title={download === null ? 'Talk' : downloadedOf(download.here, download.bytes)}
        aria-pressed={isOn}
        aria-busy={doing === 'writing' || undefined}
        aria-expanded={says === null ? undefined : true}
        data-talk-mic
        // The keyboard stays where the words go.
        onMouseDown={(event) => event.preventDefault()}
        onPointerDown={(event) => {
          if (event.button !== 0) return
          // Let go anywhere, it is told of it.
          event.currentTarget.setPointerCapture?.(event.pointerId)
          isHeld.current = true
          acts.onPress()
        }}
        onPointerUp={letGo}
        onPointerCancel={letGo}
        onLostPointerCapture={letGo}
        onClick={(event) => {
          if (event.detail === 0) acts.onToggle()
        }}
        className={cn(
          isOn ? ['grid shrink-0 place-items-center bg-main text-on-main', isBox ? 'size-8 rounded-well' : 'size-7 rounded-raised'] : ['relative', iconButtonClass(size)],
          !isBox && doing === 'rest' && 'hidden @[190px]:grid'
        )}
      >
        {doing === 'writing' ? <Turning size={isBox ? 18 : 14} /> : <MicIcon width={isBox ? (isOn ? 18 : 20) : 15} height={isBox ? (isOn ? 18 : 20) : 15} className={cn(isOn && 'text-on-main')} />}
        {download !== null && doing === 'rest' && <Downloaded share={download.bytes === 0 ? 0 : download.here / download.bytes} isBox={isBox} />}
      </button>
      {says !== null && <Says key={says.what} talk={talk} says={says} anchorRef={ref} />}
    </>
  )
}

/** The ring of something under way. */
function Turning({ size }: { size: number }): JSX.Element {
  const round = 2 * Math.PI * 6.2
  return (
    <svg viewBox="0 0 16 16" width={size} height={size} fill="none" strokeLinecap="round" strokeWidth={24 / size} aria-hidden className="animate-spin text-fg motion-reduce:animate-none">
      <circle cx="8" cy="8" r="6.2" className="stroke-fill-strong" />
      <circle cx="8" cy="8" r="6.2" stroke="currentColor" strokeDasharray={`${String(round * 0.3)} ${String(round)}`} />
    </svg>
  )
}

/** How much of the download is here, round the microphone. */
function Downloaded({ share, isBox }: { share: number; isBox: boolean }): JSX.Element {
  const round = 2 * Math.PI * 15
  const side = isBox ? 28 : 24
  return (
    <svg viewBox="0 0 32 32" width={side} height={side} fill="none" strokeWidth="1.5" strokeLinecap="round" aria-hidden className="absolute inset-0 m-auto text-fg">
      <circle cx="16" cy="16" r="15" className="stroke-fill-strong" />
      {share > 0 && <circle cx="16" cy="16" r="15" stroke="currentColor" strokeDasharray={`${String(round * Math.min(1, share))} ${String(round)}`} transform="rotate(-90 16 16)" />}
    </svg>
  )
}

const WIDTH = 300
/** Between the microphone and what stands at it. */
const GAP = 12

function Says({ talk, says, anchorRef }: { talk: TalkView; says: NonNullable<TalkView['says']>; anchorRef: RefObject<HTMLButtonElement | null> }): JSX.Element {
  const { onAway, onTurnOn, onCopy, onDrop } = talk.acts
  const view = useOwnWindow()
  const ref = useRef<HTMLDivElement>(null)
  const [at, setAt] = useState<{ below: DOMRect } | { x: number; y: number }>({ x: 0, y: 0 })
  const place = usePopup({ ref, at, anchorRef, onDismiss: onAway })
  const isOffer = says.what === 'offer'
  const isLost = says.what === 'lost'
  const isPlaced = place !== null && 'below' in at

  useEffect(() => {
    // It ends where the microphone ends.
    const mic = anchorRef.current?.getBoundingClientRect()
    if (mic !== undefined) setAt({ below: new view.DOMRect(mic.right - WIDTH, mic.top - GAP, WIDTH, mic.height + 2 * GAP) })
  }, [anchorRef, view])

  // An offer was asked for, so the keyboard goes to it, and back with it. What went wrong leaves the keyboard where the words would have gone.
  useEffect(() => {
    if (!isOffer || !isPlaced) return undefined
    const popup = ref.current
    const before = view.document.activeElement
    popup?.focus({ preventScroll: true })
    return () => {
      const now = view.document.activeElement
      if (isHTMLElement(before) && (now === view.document.body || popup?.contains(now) === true)) before.focus({ preventScroll: true })
    }
  }, [isOffer, isPlaced, view])

  // The next key says that it was read. Words are not gone with it.
  useEffect(() => {
    if (isOffer || isLost) return undefined
    view.addEventListener('keydown', onAway, true)
    return () => view.removeEventListener('keydown', onAway, true)
  }, [isOffer, isLost, onAway, view])

  const turnOn = (label: string): JSX.Element => (
    <Button kind={isOffer ? 'main' : 'plain'} onClick={onTurnOn}>
      {label}
    </Button>
  )
  return createPortal(
    <div
      ref={ref}
      role={isOffer ? 'dialog' : 'alert'}
      aria-label={isOffer ? 'Speech dictation' : undefined}
      tabIndex={-1}
      data-talk-says={says.what}
      style={{ ...(place ?? { left: 0, top: 0 }), width: WIDTH }}
      className={cn('popup fixed z-50 flex max-w-[calc(100vw-16px)] items-center gap-3 py-3 pr-3 pl-4 outline-none', !isPlaced && 'invisible')}
      // The keyboard stays where it is.
      onMouseDown={isLost ? (event) => event.preventDefault() : undefined}
      onKeyDown={(event) => {
        if (event.key !== 'Escape') return
        event.stopPropagation()
        onAway()
      }}
    >
      {says.what === 'offer' ? (
        <>
          <div className="min-w-0 flex-1">
            <p className="text-strong text-fg">Speech dictation</p>
            <p className="mt-0.5 flex gap-3 text-secondary text-fg-muted">
              {says.bytes !== null && <span>{downloadSize(says.bytes)}</span>}
              <span>Runs on this PC</span>
            </p>
          </div>
          {turnOn(says.bytes === null ? 'Turn on' : 'Download')}
        </>
      ) : (
        <>
          <p className="min-w-0 flex-1 text-secondary break-words text-fg">{says.text}</p>
          {says.what === 'trouble' && says.canRetry && turnOn('Try again')}
          {isLost && (
            <span className="flex shrink-0 items-center gap-1">
              <Button onClick={onCopy}>Copy</Button>
              <IconButton label="Dismiss" size="sm" onClick={onDrop}>
                <CloseIcon width={14} height={14} />
              </IconButton>
            </span>
          )}
        </>
      )}
    </div>,
    view.document.body
  )
}
