import { createContext, memo, use, useMemo, useState } from 'react'
import { Pressable, type TextStyle, useWindowDimensions, View } from 'react-native'
import { Icon } from '../../components/Icon'
import { Sideways } from '../../components/Sideways'
import { Text } from '../../components/Text'
import { useCopy } from '../../components/useCopy'
import { useOpenLink } from '../../pages'
import { makeStyles, MONO, radius, space, type } from '../../theme'
import { clip, CODE } from '../../../../core/src/chat/clip'
import { CELL_EDGE, columnWidths } from '../../../../core/src/chat/columns'
import { type PageSpan, withPages } from '../../../../core/src/chat/links'
import type { Block, Span } from '../../../../core/src/chat/markdown'
import type { NoteLink } from '../../../../core/src/chat/noteLinks'
import { splitFiles } from '../../../../core/src/chat/paths'
import { LinkedWordsContext } from '../linkedPages'
import { useOpenFile } from './folder'
import { More } from './More'
import { TodoMark } from './TodoCard'

/** What the links of the note on the screen do: whether one leads to nothing, and what a press does. */
export const NoteLinksContext = createContext<{
  isBroken: (link: NoteLink) => boolean
  open: (link: NoteLink) => void
} | null>(null)

interface MarkdownProps {
  blocks: readonly Block[]
  /** Whether its text can be selected, which it cannot while it is being shown. */
  selectable: boolean
}

/** An answer, drawn with native views. Nothing in it is wider than what it is in. */
export function MarkdownView({ blocks, selectable }: MarkdownProps) {
  const styles = useStyles()
  return (
    <View style={styles.blocks}>
      {blocks.map((block, index) => (
        // A block keeps its place: an answer only grows at its end.
        <BlockView key={index} block={block} selectable={selectable} />
      ))}
    </View>
  )
}

const BlockView = memo(function BlockView({ block, selectable }: { block: Block; selectable: boolean }) {
  const styles = useStyles()
  switch (block.kind) {
    case 'paragraph':
      return <Prose spans={block.spans} selectable={selectable} />
    case 'heading':
      return (
        <Prose
          spans={block.spans}
          selectable={selectable}
          heading
          style={block.level <= 2 ? styles.title : styles.heading}
        />
      )
    case 'code':
      return <CodeBlock language={block.language} text={block.text} />
    case 'list':
      return (
        <View style={styles.list}>
          {block.items.map((item, index) => (
            <View key={index} style={styles.item}>
              {item.done === null ? (
                <Text size="chat" tone="fgSubtle" style={styles.mark}>
                  {block.start === null ? '•' : `${block.start + index}.`}
                </Text>
              ) : (
                <View accessible accessibilityLabel={item.done ? 'Done' : 'Not done'} style={styles.task}>
                  <TodoMark state={item.done ? 'done' : 'pending'} />
                </View>
              )}
              <View style={styles.itemBody}>
                <MarkdownView blocks={item.blocks} selectable={selectable} />
              </View>
            </View>
          ))}
        </View>
      )
    case 'quote':
      return (
        <View style={styles.quote}>
          <MarkdownView blocks={block.blocks} selectable={selectable} />
        </View>
      )
    case 'table':
      return <Table rows={block.rows} selectable={selectable} />
    case 'rule':
      return <View style={styles.rule} />
  }
})

interface ProseProps {
  spans: readonly Span[]
  selectable: boolean
  heading?: boolean
  style?: TextStyle | undefined
}

function Prose({ spans, selectable, heading = false, style }: ProseProps) {
  const finder = use(LinkedWordsContext)?.finder ?? null
  return (
    <Text
      size="chat"
      selectable={selectable}
      // A line that is full stays as it is while the next is written.
      textBreakStrategy="simple"
      accessibilityRole={heading ? 'header' : undefined}
      style={style}
    >
      {withPages(spans, finder).map((span, index) => (
        <SpanView key={index} span={span} />
      ))}
    </Text>
  )
}

/** What the user says, with the files and the plugin pages it names as links. */
export function Words({ text }: { text: string }) {
  const finder = use(LinkedWordsContext)?.finder ?? null
  return withPages(splitFiles(text), finder).map((span, index) => <SpanView key={index} span={span} />)
}

function SpanView({ span }: { span: PageSpan }) {
  const styles = useStyles()
  const openLink = useOpenLink()
  const openFile = useOpenFile()
  const note = use(NoteLinksContext)
  const linked = use(LinkedWordsContext)
  const { text, bold, italic, struck, code, href, file, link, page, opacity } = span
  const open = href ? () => openLink(href) : link ? note && (() => note.open(link)) : file ? openFile(file.path) : page !== undefined && linked ? () => linked.open(page) : undefined
  const isBroken = link !== undefined && note?.isBroken(link) === true
  if (!bold && !italic && !struck && !code && !open && opacity === undefined) return text
  return (
    <Text
      size={code ? 'small' : 'chat'}
      tone={isBroken ? 'warn' : open ? 'accentText' : 'fg'}
      accessibilityRole={open ? 'link' : undefined}
      onPress={open ?? undefined}
      suppressHighlighting={!open}
      style={[
        styles.span,
        !code && styles.inherits,
        bold && styles.bold,
        italic && styles.italic,
        struck && styles.struck,
        code && styles.code,
        open && styles.link,
        isBroken && styles.broken,
        opacity !== undefined && { opacity }
      ]}
    >
      {text}
    </Text>
  )
}

function CodeBlock({ language, text }: { language: string; text: string }) {
  const styles = useStyles()
  const { copied, copy } = useCopy(text)
  const [whole, setWhole] = useState(false)
  const start = clip(text, CODE)
  return (
    <View style={styles.codeBlock}>
      <View style={styles.codeHead}>
        <Text size="small" tone="fgMuted" numberOfLines={1} style={styles.language}>
          {language || 'text'}
        </Text>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={copied ? 'Copied' : 'Copy the code'}
          onPress={copy}
          hitSlop={{ top: 9, bottom: 9, left: 9, right: 4 }}
          style={({ pressed }) => [styles.copy, pressed && styles.pressed]}
        >
          <Icon name={copied ? 'check' : 'copy'} size={14} tone="fgMuted" />
          <Text size="small" tone="fgMuted">
            {copied ? 'Copied' : 'Copy'}
          </Text>
        </Pressable>
      </View>
      <Sideways contentContainerStyle={styles.codeBody}>
        <Text mono tone="soft" style={styles.codeText}>
          {whole ? text : start.text}
        </Text>
      </Sideways>
      {!whole && start.more !== null && (
        <More label={start.more} onPress={() => setWhole(true)} style={styles.codeMore} />
      )}
    </View>
  )
}

function Table({ rows, selectable }: { rows: Extract<Block, { kind: 'table' }>['rows']; selectable: boolean }) {
  const styles = useStyles()
  const { fontScale } = useWindowDimensions()
  const widths = useMemo(() => columnWidths(rows, fontScale), [rows, fontScale])
  return (
    <Sideways>
      <View>
        {rows.map((row, index) => (
          <View key={index} style={[styles.tableRow, index > 0 && styles.tableLine]}>
            {widths.map((width, column) => (
              <View key={column} style={[styles.cell, column === 0 ? [styles.firstCell, { width: width - CELL_EDGE }] : { width }]}>
                <Prose
                  spans={row[column] ?? []}
                  selectable={selectable}
                  style={index === 0 ? styles.headText : styles.cellText}
                />
              </View>
            ))}
          </View>
        ))}
      </View>
    </Sideways>
  )
}

const useStyles = makeStyles(({ colors, fills }) => ({
  blocks: { gap: 10 },
  title: { ...type.title, marginTop: 6 },
  heading: { fontWeight: 600, marginTop: 6 },
  // A span takes its size from the text it is in, except code.
  span: { lineHeight: undefined },
  inherits: { fontSize: undefined, fontWeight: undefined, letterSpacing: undefined },
  bold: { fontWeight: 500 },
  italic: { fontStyle: 'italic' },
  struck: { textDecorationLine: 'line-through' },
  code: { fontFamily: MONO, backgroundColor: fills.plain },
  link: { textDecorationLine: 'underline' },
  broken: { textDecorationStyle: 'dashed' },
  list: { gap: 4 },
  item: { flexDirection: 'row', gap: space.sm },
  mark: { minWidth: 14, textAlign: 'right' },
  itemBody: { flex: 1, minWidth: 0 },
  task: { width: 16, height: type.chat.lineHeight, alignItems: 'center', justifyContent: 'center' },
  quote: { paddingLeft: space.md, borderLeftWidth: 2, borderLeftColor: fills.strong },
  rule: { height: 1, marginVertical: 6, backgroundColor: colors.border },
  codeBlock: {
    marginVertical: 2,
    borderRadius: radius.island,
    backgroundColor: fills.faint,
    overflow: 'hidden'
  },
  codeHead: {
    height: 38,
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'space-between',
    paddingLeft: space.md,
    paddingRight: space.xs
  },
  language: { flexShrink: 1 },
  copy: { height: 30, flexDirection: 'row', alignItems: 'center', gap: 6, paddingHorizontal: 10, borderRadius: radius.segment, backgroundColor: 'transparent' },
  pressed: { backgroundColor: fills.plain },
  codeBody: { paddingHorizontal: space.md, paddingTop: 2, paddingBottom: space.md },
  codeMore: { paddingTop: 0, paddingBottom: 10, paddingHorizontal: space.md },
  codeText: { fontSize: 13, lineHeight: 20, letterSpacing: -0.26 },
  tableRow: { flexDirection: 'row' },
  tableLine: { borderTopWidth: 1, borderTopColor: colors.border },
  cell: { paddingHorizontal: CELL_EDGE, paddingVertical: 7 },
  // Its words stand where the text over the table does.
  firstCell: { paddingLeft: 0 },
  headText: { fontSize: 14, lineHeight: 20, fontWeight: 600 },
  cellText: { fontSize: 14, lineHeight: 20 }
}))
