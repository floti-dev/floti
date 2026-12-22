import { memo, useMemo, useState } from 'react'
import { Linking, Pressable, ScrollView, type TextStyle, useWindowDimensions, View } from 'react-native'
import { Icon } from '../../components/Icon'
import { Text } from '../../components/Text'
import { useCopy } from '../../components/useCopy'
import { makeStyles, MONO, radius, space } from '../../theme'
import { clip, type Limit } from './clip'
import { CELL_EDGE, columnWidths } from './columns'
import type { Block, Span } from './markdown'
import { More } from './More'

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
                <Text tone="fgSubtle" style={[styles.prose, styles.mark]}>
                  {block.start === null ? '•' : `${block.start + index}.`}
                </Text>
              ) : (
                <View
                  accessible
                  accessibilityLabel={item.done ? 'Done' : 'Not done'}
                  style={[styles.task, item.done && styles.taskDone]}
                >
                  {item.done && <Icon name="check" size={11} tone="success" />}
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
  const styles = useStyles()
  return (
    <Text
      selectable={selectable}
      // A line that is full stays as it is while the next is written.
      textBreakStrategy="simple"
      accessibilityRole={heading ? 'header' : undefined}
      style={[styles.prose, style]}
    >
      {spans.map((span, index) => (
        <SpanView key={index} span={span} />
      ))}
    </Text>
  )
}

function SpanView({ span }: { span: Span }) {
  const styles = useStyles()
  const { text, bold, italic, struck, code, href, opacity } = span
  if (!bold && !italic && !struck && !code && !href && opacity === undefined) return text
  return (
    <Text
      size={code ? 'small' : 'body'}
      tone={href ? 'accentText' : 'fg'}
      accessibilityRole={href ? 'link' : undefined}
      onPress={href ? () => void Linking.openURL(href).catch(() => {}) : undefined}
      suppressHighlighting={!href}
      style={[
        styles.span,
        bold && styles.bold,
        italic && styles.italic,
        struck && styles.struck,
        code && styles.code,
        href !== undefined && styles.link,
        opacity !== undefined && { opacity }
      ]}
    >
      {text}
    </Text>
  )
}

/** The most of a code block shown before the rest is asked for. Copy takes all of it. */
const CODE: Limit = { lines: 60, characters: 4_000 }

function CodeBlock({ language, text }: { language: string; text: string }) {
  const styles = useStyles()
  const { copied, copy } = useCopy(text)
  const [whole, setWhole] = useState(false)
  const start = clip(text, CODE)
  return (
    <View style={styles.codeBlock}>
      <View style={styles.codeHead}>
        <Text size="meta" tone="fgSubtle" mono numberOfLines={1} style={styles.language}>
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
      <ScrollView horizontal nestedScrollEnabled contentContainerStyle={styles.codeBody}>
        <Text mono style={styles.codeText}>
          {whole ? text : start.text}
        </Text>
      </ScrollView>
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
    <View style={styles.table}>
      <ScrollView horizontal nestedScrollEnabled>
        <View>
          {rows.map((row, index) => (
            <View key={index} style={[styles.tableRow, index === 0 ? styles.tableHead : styles.tableLine]}>
              {widths.map((width, column) => (
                <View key={column} style={[styles.cell, { width }]}>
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
      </ScrollView>
    </View>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  blocks: { gap: 10 },
  prose: { lineHeight: 23 },
  title: { fontSize: 17, fontWeight: 500, marginTop: 6 },
  heading: { fontWeight: 500, marginTop: 6 },
  // A span takes its size from the text it is in, except code.
  span: { lineHeight: undefined },
  bold: { fontWeight: 500 },
  italic: { fontStyle: 'italic' },
  struck: { textDecorationLine: 'line-through' },
  code: { fontFamily: MONO, backgroundColor: colors.surfaceRaised },
  link: { textDecorationLine: 'underline' },
  list: { gap: 4 },
  item: { flexDirection: 'row', gap: space.sm },
  mark: { minWidth: 14, textAlign: 'right' },
  itemBody: { flex: 1, minWidth: 0 },
  task: {
    width: 16,
    height: 16,
    marginTop: 3,
    alignItems: 'center',
    justifyContent: 'center',
    borderWidth: 1.5,
    borderColor: colors.fgSubtle,
    borderRadius: 8
  },
  taskDone: { borderColor: colors.success },
  quote: { paddingLeft: space.md, borderLeftWidth: 1, borderLeftColor: colors.borderStrong },
  rule: { height: 1, marginVertical: 6, backgroundColor: colors.borderStrong },
  codeBlock: {
    marginVertical: 2,
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: radius.island,
    backgroundColor: colors.surfaceSunken,
    overflow: 'hidden'
  },
  codeHead: {
    height: 34,
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'space-between',
    paddingLeft: space.md,
    paddingRight: space.xs,
    borderBottomWidth: 1,
    borderBottomColor: colors.border
  },
  language: { flexShrink: 1 },
  copy: { height: 30, flexDirection: 'row', alignItems: 'center', gap: 6, paddingHorizontal: 10, borderRadius: 6 },
  pressed: { backgroundColor: colors.hover },
  codeBody: { paddingHorizontal: space.md, paddingVertical: 10 },
  codeMore: { paddingTop: 0, paddingBottom: 10, paddingHorizontal: space.md },
  codeText: { fontSize: 12.5, lineHeight: 19 },
  table: { borderWidth: 1, borderColor: colors.border, borderRadius: radius.island, overflow: 'hidden' },
  tableRow: { flexDirection: 'row' },
  tableHead: { backgroundColor: colors.surface },
  tableLine: { borderTopWidth: 1, borderTopColor: colors.border },
  cell: { paddingHorizontal: CELL_EDGE, paddingVertical: 7 },
  headText: { fontSize: 14, lineHeight: 20, fontWeight: 500 },
  cellText: { fontSize: 14, lineHeight: 20 }
}))
