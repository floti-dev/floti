import { useCallback, useEffect, useImperativeHandle, useMemo, useRef, useState, type DragEvent, type JSX, type ReactNode, type Ref } from 'react'
import { gapOver, namedOnce, pending, type Outgoing, type Row } from '@floti/core/chat'
import { cn } from '../../lib/cn'
import { Button } from '../Button'
import { EmptyState } from '../EmptyState'
import { BehindIcon, ConsoleIcon, ResumeIcon } from '../icons'
import { ChatContext, HoldContext, useChatWorld, type ChatWorld } from './context'
import { FactsLine } from './FactsLine'
import { Going, StatusLine } from './Foot'
import { MessageBox } from './MessageBox'
import { Asks, Request } from './Request'
import { RowSlot } from './Row'
import type { ChatProps } from './types'
import { SessionSide, SideAsks, SideLine } from './side/SessionSide'
import { sectionsOf } from './side/sections'
import { useWide } from './side/useWide'
import { isNews, useReading } from './useReading'

/**
 * Everything said stands in one column, whatever the panel's width. Beside a
 * side, words in it are set narrower (`READS`). Without one the column is the
 * words', and what gains from room reaches out of it on both sides (chat.css).
 */
const COLUMN = 'mx-auto w-full max-w-[1028px]'
/** The message box's without a side: as far as anything reaches. */
const BOX = 'mx-auto w-full max-w-[1136px]'
/** How many rows each side of the reader are drawn at once as a chat comes back. */
const AROUND = 30

/**
 * One session's conversation and the box that writes to it (DESIGN.md
 * §5e). Everything it shows is given to it, and everything the user does
 * is told: it knows nothing of hosts, panels or how an agent is reached.
 */
export function Chat(props: ChatProps): JSX.Element {
  const { agent, folder, place, conversation, revealing, enters, outbox, status, request, asks, ended, live, main, pictures, artifacts, childSessions, linkedPages, takesPictures, side, actions } = props
  const { phase, rows } = conversation
  const { backend, name } = agent
  const box = useRef<HTMLTextAreaElement>(null)
  const toBox = useCallback(() => box.current?.focus({ preventScroll: true }), [])
  const world = useMemo<ChatWorld>(
    () => ({ agent: { backend, name }, folder, artifacts, childSessions, linkedPages, enters, place, revealing, pictures, actions, toBox }),
    [backend, name, folder, artifacts, childSessions, linkedPages, enters, place, revealing, pictures, actions, toBox]
  )
  const going = pending(outbox.items, rows)
  useImperativeHandle<HTMLTextAreaElement | null, HTMLTextAreaElement | null>(props.boxRef, () => box.current)
  const { ref, wide } = useWide()
  const sections = side === undefined ? [] : sectionsOf(side.holds)
  const children = side?.holds.asks ?? []
  // Each its own: a press meant for one is not on the next.
  const own =
    ended !== null ? null : request !== null ? (
      <Request key={request.prompt.id} prompt={request.prompt} state={request.state} live={live} main={main} />
    ) : asks !== null ? (
      <Asks says={asks} main={main} />
    ) : null
  const hasSide = sections.length > 0 || own !== null || children.length > 0
  const offered = side !== undefined && hasSide && wide
  const beside = offered && !side.hidden
  const onOffered = side?.onOffered
  useEffect(() => {
    if (!offered || onOffered === undefined) return
    onOffered(true)
    return () => onOffered(false)
  }, [offered, onOffered])
  // While something asks for the user, its answer is the one main button.
  const asking = own !== null || children.some((child) => child.request !== null && child.request.answers.length > 0)
  const [dropping, setDropping] = useState(false)
  const takesDrop = (event: DragEvent): boolean => takesPictures && ended === null && event.dataTransfer.types.includes('Files')

  return (
    <ChatContext value={world}>
      <div
        ref={ref}
        data-chat
        onDragOver={(event) => {
          if (!takesDrop(event)) return
          event.preventDefault()
          event.dataTransfer.dropEffect = 'copy'
          setDropping(true)
        }}
        onDragLeave={(event) => {
          if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setDropping(false)
        }}
        onDrop={(event) => {
          setDropping(false)
          if (!takesDrop(event)) return
          event.preventDefault()
          actions.onAddPictures([...event.dataTransfer.files])
        }}
        className={cn('relative flex h-full min-h-0 min-w-0 text-chat text-fg', dropping && 'outline-2 -outline-offset-2 outline-accent')}
      >
        <div className="relative flex min-w-0 flex-1 flex-col">
          {phase === 'ready' ? (
            <Talk plain={!beside} conversation={conversation} going={going} sends={outbox.sends} live={live && ended === null} status={status} />
          ) : (
            <div className="flex min-h-0 flex-1 flex-col overflow-y-auto px-4">
              <div className="min-h-0 flex-1">
                <Nothing phase={phase} ended={ended !== null} status={status} onTerminal={actions.onTerminal} />
              </div>
              {going.length > 0 && (
                <Column plain={!beside} className="pb-6">
                  <Going items={going} live={live && ended === null} />
                </Column>
              )}
            </div>
          )}
          <div className={cn('shrink-0 px-4 pb-3', side !== undefined && !beside && hasSide && 'bg-canvas pt-2')}>
            <div className={cn(beside ? COLUMN : BOX, 'flex flex-col gap-2')}>
              {side !== undefined && !beside && (
                <>
                  {sections.length > 0 && <SideLine sections={sections} holds={side.holds} acts={side.acts} />}
                  {children.length > 0 && (
                    <div className="max-h-[40cqh] overflow-y-auto">
                      <SideAsks holds={side.holds} acts={side.acts} main={main && own === null} />
                    </div>
                  )}
                </>
              )}
              {!beside && own}
              {ended === null ? (
                <MessageBox
                  to={props.name}
                  draft={outbox.draft}
                  pictures={outbox.pictures}
                  trouble={outbox.trouble}
                  back={outbox.back}
                  improved={outbox.improved}
                  commands={props.commands}
                  takesPictures={takesPictures}
                  live={live}
                  stop={props.stop}
                  main={main && !asking}
                  talk={props.talk}
                  boxRef={box}
                />
              ) : (
                <Ended {...ended} main={main && !asking} />
              )}
              <FactsLine facts={props.facts} />
            </div>
          </div>
        </div>
        {beside && <SessionSide sections={sections} holds={side.holds} acts={side.acts} main={main} request={own} />}
      </div>
    </ChatContext>
  )
}

/** What stands in the column. It is the same elements in either form, so nothing said is drawn anew as a side comes or goes. */
function Column({ plain, className, ref, children }: { plain: boolean; className: string; ref?: Ref<HTMLDivElement>; children: ReactNode }): JSX.Element {
  return (
    <div data-chat-plain={plain || undefined} className={cn('mx-auto w-full px-1.5', plain ? 'max-w-[1148px]' : 'max-w-[1028px]')}>
      <div className="chat-room">
        <div ref={ref} className={cn('chat-words', className)}>
          {children}
        </div>
      </div>
    </div>
  )
}

interface TalkProps {
  /** Nothing is beside it. */
  plain: boolean
  conversation: ChatProps['conversation']
  going: readonly Outgoing[]
  sends: number
  live: boolean
  status: ChatProps['status']
}

/** What was said, from its end or from where the user was. */
function Talk({ plain, conversation: { rows, earlier }, going, sends, live, status }: TalkProps): JSX.Element {
  const { place, actions } = useChatWorld()
  const { scroller, content, onScroll, watch, holds, leftAt, toEnd } = useReading({
    rows,
    earlier,
    place,
    sends,
    onEarlier: actions.onEarlier,
    onLatest: actions.onLatest
  })
  return (
    <HoldContext value={holds}>
      <div className="relative min-h-0 flex-1">
        <div
          ref={scroller}
          role="region"
          aria-label="Conversation"
          tabIndex={0}
          onScroll={onScroll}
          // The reading keeps its own place: the browser's anchor would move the list a second time.
          className="h-full overflow-y-auto px-4 outline-none [overflow-anchor:none] [scrollbar-gutter:stable_both-edges]"
        >
          <Column plain={plain} ref={content} className="pt-[22px] pb-6">
            <Earlier earlier={earlier} onAgain={actions.onEarlier} />
            <Rows rows={rows} at={place.at?.key ?? null} watch={watch} />
            <Going items={going} live={live} />
            {status !== null && <StatusLine status={status} />}
          </Column>
        </div>
        {leftAt !== null && <ToLatest rows={rows} leftAt={leftAt} onPress={toEnd} />}
      </div>
    </HoldContext>
  )
}

function Rows({ rows, at, watch }: { rows: readonly Row[]; at: string | null; watch: Parameters<typeof RowSlot>[0]['watch'] }): JSX.Element[] {
  const found = at === null ? -1 : rows.findIndex(({ key }) => key === at)
  const reader = found < 0 ? rows.length - 1 : found
  const named = namedOnce(rows)
  return rows.map((row, index) => (
    <RowSlot key={row.key} row={row} gap={gapOver(rows[index - 1], row)} named={named.has(row.key)} first={Math.abs(index - reader) <= AROUND} watch={watch} />
  ))
}

function Earlier({ earlier, onAgain }: { earlier: ChatProps['conversation']['earlier']; onAgain: () => void }): JSX.Element | null {
  if (earlier === 'loading') return <p className="pb-3 text-center text-meta text-fg-subtle">Loading earlier messages…</p>
  if (earlier !== 'failed') return null
  return (
    <p role="alert" className="flex items-center justify-center gap-2 pb-3 text-secondary text-fg-muted">
      Couldn’t load earlier messages
      <Button size="xs" onClick={onAgain}>
        Try again
      </Button>
    </p>
  )
}

function ToLatest({ rows, leftAt, onPress }: { rows: readonly Row[]; leftAt: string; onPress: () => void }): JSX.Element {
  const seen = rows.findIndex(({ key }) => key === leftAt)
  const unseen = seen < 0 ? 0 : rows.slice(seen + 1).filter(isNews).length
  return (
    <button
      type="button"
      aria-label={unseen > 0 ? `Jump to latest, ${String(unseen)} new` : undefined}
      onClick={onPress}
      className="popup absolute bottom-3 left-1/2 flex h-8 -translate-x-1/2 items-center gap-1.5 pr-3.5 pl-2.5 text-secondary whitespace-nowrap hover:bg-fill-strong"
    >
      <BehindIcon width={14} height={14} className="text-fg-muted" />
      Jump to latest
      {unseen > 0 && <span className="text-fg-muted tabular-nums">{unseen} new</span>}
    </button>
  )
}

/** In place of a conversation there is none of, saying which of the reasons it is. */
function Nothing({ phase, ended, status, onTerminal }: { phase: ChatProps['conversation']['phase']; ended: boolean; status: ChatProps['status']; onTerminal: () => void }): JSX.Element {
  const icon = <ConsoleIcon width={18} height={18} />
  // Under the way to the terminal, not beside it.
  const doing = status !== null && (
    <div className="flex basis-full justify-center">
      <StatusLine status={status} />
    </div>
  )
  if (phase === 'loading') return <EmptyState name="chat-loading" icon={icon} title="Loading conversation…" />
  if (phase === 'none') return <EmptyState name="chat-none" icon={icon} title={ended ? 'Nothing was said' : 'Nothing said yet'} actions={doing} />
  return <EmptyState name="chat-unknown" icon={icon} title="Can’t show this conversation" action={{ label: 'Open terminal', onClick: onTerminal, secondary: true }} actions={doing} />
}

function Ended({ says, onResume, main }: { says: string; onResume: (() => void) | null; main: boolean }): JSX.Element {
  return (
    <div className="flex min-h-12 items-center gap-2 rounded-sheet bg-fill-faint py-2 pr-2 pl-4">
      <span className="min-w-0 flex-1 truncate text-secondary text-fg-muted">{says}</span>
      {onResume !== null && (
        <Button kind={main ? 'main' : 'plain'} icon={<ResumeIcon width={14} height={14} />} onClick={onResume}>
          Resume
        </Button>
      )}
    </div>
  )
}
