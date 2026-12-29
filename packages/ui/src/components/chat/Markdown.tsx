import { memo, type JSX, type MouseEvent } from 'react'
import { clip, CODE, splitFiles, withPages, type Block, type PageSpan, type Span } from '@floti/core/chat'
import { cn } from '../../lib/cn'
import { useCopyFeedback } from '../../lib/copyFeedback'
import { Button } from '../Button'
import { CheckIcon, CopyIcon } from '../icons'
import { StateMark } from '../StateMark'
import { useChatWorld } from './context'
import { More, useWhole } from './More'
import { Reach } from './Reach'

/** How wide words are set beside a side: a line longer than this is hard to read. Code, tables and changes take the whole column. */
export const READS = 'max-w-(--chat-reads)'

/**
 * An answer's Markdown, from its blocks: no HTML of a conversation is ever
 * drawn, unlike a note's, whose page `MarkdownBody` shows as main rendered it.
 */
export function Markdown({ id, blocks, nested = false }: { id: string; blocks: readonly Block[]; nested?: boolean }): JSX.Element {
  return (
    <div className="flex flex-col gap-2.5">
      {blocks.map((block, index) => (
        // A block keeps its place: an answer only grows at its end.
        <BlockView key={index} id={`${id} ${String(index)}`} block={block} nested={nested} />
      ))}
    </div>
  )
}

const BlockView = memo(function BlockView({ id, block, nested }: { id: string; block: Block; nested: boolean }): JSX.Element {
  switch (block.kind) {
    case 'paragraph':
      return (
        <p className={cn(READS, 'break-words whitespace-pre-wrap')}>
          <Spans spans={block.spans} />
        </p>
      )
    case 'heading':
      return (
        <p role="heading" aria-level={Math.min(6, block.level + 2)} className={cn(READS, 'mt-1.5 break-words text-fg', block.level <= 2 ? 'text-title' : 'text-heading')}>
          <Spans spans={block.spans} />
        </p>
      )
    case 'code':
      return reaching(<Code id={id} language={block.language} text={block.text} />, nested, true)
    case 'list': {
      const List = block.start === null ? 'ul' : 'ol'
      return (
        <List className="m-0 flex list-none flex-col gap-1 p-0">
          {block.items.map((item, index) => (
            <li key={index} className="flex gap-2">
              {item.done === null ? (
                <span aria-hidden={block.start === null} className="min-w-3.5 shrink-0 text-right text-fg-subtle tabular-nums">
                  {block.start === null ? '•' : `${String(block.start + index)}.`}
                </span>
              ) : (
                <span role="img" aria-label={item.done ? 'Done' : 'Not done'} className="grid h-[22px] w-4 shrink-0 place-items-center">
                  <TodoMark done={item.done} />
                </span>
              )}
              <div className="min-w-0 flex-1">
                <Markdown id={`${id} ${String(index)}`} blocks={item.blocks} nested />
              </div>
            </li>
          ))}
        </List>
      )
    }
    case 'quote':
      return (
        <blockquote className="m-0 border-l-2 border-fill-strong pl-3 text-fg-muted">
          <Markdown id={id} blocks={block.blocks} nested />
        </blockquote>
      )
    case 'table':
      return reaching(<Table rows={block.rows} />, nested)
    case 'rule':
      return <hr className="my-1.5 w-full border-0 border-t border-border" />
  }
})

/** What gains from room reaches out of the words, but in a list or a quote, whose own place it keeps. */
const reaching = (wide: JSX.Element, nested: boolean, whole = false): JSX.Element => (nested ? wide : <Reach whole={whole}>{wide}</Reach>)

/** Where a to-do stands: a tick, an open ring under way, and a thin closed one. */
export function TodoMark({ done, now = false }: { done: boolean; now?: boolean | undefined }): JSX.Element {
  return done ? <CheckIcon width={14} height={14} className="text-fg-muted" /> : <StateMark state={now ? 'busy' : 'idle'} />
}

/** What the user says, with the files it names as links. */
export function Words({ text }: { text: string }): JSX.Element {
  return <Spans spans={splitFiles(text)} />
}

function Spans({ spans }: { spans: readonly Span[] }): JSX.Element[] {
  const { linkedPages } = useChatWorld()
  return withPages(spans, linkedPages).map((span, index) => <SpanView key={index} span={span} />)
}

function SpanView({ span: { text, bold, italic, struck, code, href, file, page, opacity } }: { span: PageSpan }): JSX.Element {
  const { actions } = useChatWorld()
  const look = cn(
    bold && 'font-medium',
    italic && 'italic',
    struck && 'line-through',
    code && 'rounded-mark bg-fill px-1 py-px font-mono text-[0.88em]',
    (href !== undefined || file || page !== undefined) && 'text-accent-text underline underline-offset-2'
  )
  if (href === undefined && !file && page === undefined) {
    return (
      <span className={look || undefined} style={opacity === undefined ? undefined : { opacity }}>
        {text}
      </span>
    )
  }
  // The window itself goes nowhere: whichever button is pressed, the app opens it.
  const open = (event: MouseEvent): void => {
    event.preventDefault()
    if (event.button > 1) return
    if (href !== undefined) actions.onOpenLink(href)
    else if (file) actions.onOpenFile(file.path, file.line)
    else if (page !== undefined) actions.onOpenLinked(page)
  }
  return (
    <a href={href ?? '#'} title={href ?? file?.path} draggable={false} onClick={open} onAuxClick={open} className={look} style={opacity === undefined ? undefined : { opacity }}>
      {text}
    </a>
  )
}

function Code({ id, language, text }: { id: string; language: string; text: string }): JSX.Element {
  const { actions } = useChatWorld()
  const [copied, copy] = useCopyFeedback(() => actions.onCopy(text))
  const { whole, more } = useWhole(`code ${id}`, clip(text, CODE).more)
  return (
    <div className="my-0.5 overflow-hidden rounded-field bg-canvas">
      <div className="flex h-8 items-center justify-between pr-1 pl-3 text-meta text-fg-muted">
        <span className="truncate">{language || 'text'}</span>
        <Button
          kind="quiet"
          size="xs"
          aria-label={copied === 'copied' ? 'Copied' : copied === 'refused' ? 'Not copied' : 'Copy the code'}
          icon={copied === 'copied' ? <CheckIcon width={14} height={14} /> : <CopyIcon width={14} height={14} />}
          onClick={copy}
        >
          {copied === 'copied' ? 'Copied' : copied === 'refused' ? 'Not copied' : 'Copy'}
        </Button>
      </div>
      <pre className="m-0 overflow-x-auto px-3 pt-0.5 pb-3 font-mono text-code text-soft">{whole ? text : clip(text, CODE).text}</pre>
      {more !== null && <More {...more} className="mx-1 mb-1.5" />}
    </div>
  )
}

function Table({ rows }: { rows: Extract<Block, { kind: 'table' }>['rows'] }): JSX.Element {
  const [head, ...body] = rows
  const cell = 'max-w-[320px] px-2.5 py-1.5 text-left align-top first:pl-0 last:pr-0'
  return (
    <div className="overflow-x-auto">
      <table className="border-collapse text-body">
        <thead>
          <tr>
            {head?.map((spans, index) => (
              <th key={index} scope="col" className={cn(cell, 'font-medium')}>
                <Spans spans={spans} />
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {body.map((row, index) => (
            <tr key={index} className="border-t border-border">
              {row.map((spans, column) => (
                <td key={column} className={cell}>
                  <Spans spans={spans} />
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}
