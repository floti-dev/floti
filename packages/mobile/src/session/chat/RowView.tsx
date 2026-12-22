import { memo, useState, useSyncExternalStore } from 'react'
import { Pressable, View } from 'react-native'
import Animated, { Easing, FadeInDown } from 'react-native-reanimated'
import { Text } from '../../components/Text'
import { makeStyles, motion, radius, space } from '../../theme'
import { Glyph, type GlyphName } from '../Glyph'
import type { Conversation } from './conversation'
import { Expandable } from './Expandable'
import { MarkdownView } from './MarkdownView'
import { parse, take } from './markdown'
import type { Row, ToolBlock } from './rows'

const RISE = FadeInDown.duration(motion.quick)
  .easing(Easing.bezier(...motion.curve))
  .withInitialValues({ opacity: 0, transform: [{ translateY: 8 }] })

interface RowProps {
  row: Row
  conversation: Conversation
}

/** One row of the chat. One that has just come fades in and rises, once. */
export const RowView = memo(function RowView({ row, conversation }: RowProps) {
  const [entering] = useState(() => (conversation.enters(row.key) ? RISE : undefined))
  return <Animated.View entering={entering}>{contentOf(row, conversation)}</Animated.View>
})

function contentOf(row: Row, conversation: Conversation) {
  if (row.kind === 'tools') {
    const [only] = row.tools
    return row.tools.length === 1 && only ? <ToolRow tool={only} /> : <ToolRun id={row.key} tools={row.tools} />
  }
  const { id, kind, text } = row.block
  switch (kind) {
    case 'user':
      return <Said text={text} />
    case 'assistant':
      return <Answer id={id} text={text} conversation={conversation} />
    case 'thinking':
      return <Thinking id={id} text={text} />
  }
}

/** The most of a message shown before the rest is asked for. */
const SAID_LINES = 24
const SAID_CHARACTERS = 1_600

function Said({ text }: { text: string }) {
  const styles = useStyles()
  const [whole, setWhole] = useState(false)
  const start = text.split('\n', SAID_LINES).join('\n').slice(0, SAID_CHARACTERS)
  const cut = !whole && start.length < text.length
  return (
    <View style={styles.said}>
      <View style={styles.bubble}>
        <Text selectable style={styles.saidText}>
          {cut ? `${start.trimEnd()}…` : text}
        </Text>
        {cut && <More label="Show all of it" onPress={() => setWhole(true)} />}
      </View>
    </View>
  )
}

function More({ label, onPress }: { label: string; onPress: () => void }) {
  const styles = useStyles()
  return (
    <Pressable accessibilityRole="button" onPress={onPress} hitSlop={{ top: 8, bottom: 8 }} style={styles.more}>
      <Text size="small" tone="accentText">
        {label}
      </Text>
    </Pressable>
  )
}

function Answer({ id, text, conversation }: { id: string; text: string; conversation: Conversation }) {
  const { revealing } = conversation
  // Every other answer reads null, and is not drawn again.
  const units = useSyncExternalStore(revealing.subscribe, () => {
    const now = revealing.get()
    return now?.id === id ? now.units : null
  })
  const blocks = parse(text)
  const whole = units === null
  // The same views throughout, so nothing is drawn anew when it is whole.
  return (
    <Pressable
      accessible={!whole}
      accessibilityLabel={whole ? undefined : text}
      disabled={whole}
      onPress={() => conversation.showAll()}
    >
      <MarkdownView blocks={whole ? blocks : take(blocks, units)} selectable={whole} />
    </Pressable>
  )
}

function Thinking({ id, text }: { id: string; text: string }) {
  const styles = useStyles()
  return (
    <Expandable
      id={id}
      label="Thought"
      headStyle={styles.thinkingHead}
      head={
        <>
          <Glyph name="spark" />
          <Text size="small" tone="fgSubtle">
            Thought
          </Text>
        </>
      }
    >
      {() => (
        <Text size="secondary" tone="fgMuted" selectable style={styles.thought}>
          {text}
        </Text>
      )}
    </Expandable>
  )
}

function ToolRun({ id, tools }: { id: string; tools: readonly ToolBlock[] }) {
  const styles = useStyles()
  const names = [...new Set(tools.map(({ name }) => name))].join(', ')
  const failed = tools.filter(({ state }) => state === 'failed').length
  const running = tools.some(({ state }) => state === 'running')
  const title = `Used ${tools.length} tools`
  const state = running ? 'running' : failed > 0 ? `${failed} failed` : null
  return (
    <View style={styles.tool}>
      <Expandable
        id={`run ${id}`}
        label={[title, names, state].filter(Boolean).join(', ')}
        head={
          <>
            <Glyph name="layers" />
            <Text size="secondary" tone="fgMuted">
              {title}
            </Text>
            <Text size="small" tone="fgMuted" numberOfLines={1} style={styles.summary}>
              {names}
            </Text>
            {state !== null && <State text={state} bad={!running} />}
          </>
        }
      >
        {() =>
          tools.map((tool) => (
            <View key={tool.id} style={styles.line}>
              <ToolLine tool={tool} inRun />
            </View>
          ))
        }
      </Expandable>
    </View>
  )
}

function ToolRow({ tool }: { tool: ToolBlock }) {
  const styles = useStyles()
  return (
    <View style={styles.tool}>
      <ToolLine tool={tool} />
    </View>
  )
}

function ToolLine({ tool, inRun = false }: { tool: ToolBlock; inRun?: boolean }) {
  const styles = useStyles()
  const { id, name, summary, state } = tool
  return (
    <Expandable
      id={id}
      label={[name, summary, state === 'done' ? null : state].filter(Boolean).join(', ')}
      headStyle={inRun ? styles.inRun : undefined}
      head={
        <>
          <Glyph name={glyphOf(name)} />
          <Text size="secondary" tone="fgMuted" numberOfLines={1} style={styles.name}>
            {name}
          </Text>
          <Text mono numberOfLines={1} style={[styles.summary, styles.subject]}>
            {summary}
          </Text>
          {state !== 'done' && <State text={state} bad={state === 'failed'} />}
        </>
      }
    >
      {() => <ToolOutput tool={tool} />}
    </Expandable>
  )
}

function State({ text, bad }: { text: string; bad: boolean }) {
  return (
    <Text size="meta" tone={bad ? 'danger' : 'accentText'}>
      {text}
    </Text>
  )
}

/** The most lines of an output shown before the rest is asked for. */
const OUTPUT_LINES = 40

function ToolOutput({ tool: { summary, state, output } }: { tool: ToolBlock }) {
  const styles = useStyles()
  const [whole, setWhole] = useState(false)
  const lines = output?.text.split('\n') ?? []
  const left = whole ? 0 : Math.max(0, lines.length - OUTPUT_LINES)
  return (
    <View style={styles.output}>
      {summary !== '' && (
        <Text mono selectable style={styles.outputText}>
          {summary}
        </Text>
      )}
      {output === null ? (
        <Text size="meta" tone="fgSubtle">
          {state === 'running' ? 'It has not answered yet.' : 'It answered with nothing to read.'}
        </Text>
      ) : (
        <Text mono tone="fgMuted" selectable style={styles.outputText}>
          {left > 0 ? lines.slice(0, OUTPUT_LINES).join('\n') : output.text}
        </Text>
      )}
      {left > 0 && <More label={`Show ${left} more ${left === 1 ? 'line' : 'lines'}`} onPress={() => setWhole(true)} />}
      {left === 0 && output?.truncated && (
        <Text size="meta" tone="fgSubtle">
          It answered more. This is the first of it.
        </Text>
      )}
    </View>
  )
}

/** What the usual tools of the agents do. Any other is a tool. */
const GLYPHS: readonly (readonly [RegExp, GlyphName])[] = [
  [/bash|shell|terminal|command|exec/i, 'terminal'],
  [/edit|write|patch|replace/i, 'pencil'],
  [/grep|glob|search|find|list/i, 'search'],
  [/read|view|open|fetch/i, 'file'],
  [/task|agent/i, 'agent']
]

function glyphOf(tool: string): GlyphName {
  return GLYPHS.find(([names]) => names.test(tool))?.[1] ?? 'tool'
}

const useStyles = makeStyles(({ colors }) => ({
  said: { alignItems: 'flex-end', paddingLeft: 40 },
  bubble: {
    maxWidth: '100%',
    paddingLeft: 13,
    paddingRight: space.md,
    paddingTop: space.sm,
    paddingBottom: 9,
    backgroundColor: colors.surfaceRaised,
    borderRadius: radius.island,
    borderLeftWidth: 2,
    borderLeftColor: colors.accent
  },
  saidText: { lineHeight: 22 },
  more: { alignSelf: 'flex-start', paddingTop: space.xs },
  thinkingHead: { minHeight: 34, paddingLeft: 2, paddingRight: 2, alignSelf: 'flex-start' },
  thought: {
    marginLeft: 9,
    marginVertical: 2,
    paddingLeft: space.lg,
    paddingVertical: 2,
    borderLeftWidth: 1,
    borderLeftColor: colors.borderStrong
  },
  tool: {
    backgroundColor: colors.surface,
    borderWidth: 1,
    borderColor: colors.border,
    borderRadius: radius.island,
    overflow: 'hidden'
  },
  line: { borderTopWidth: 1, borderTopColor: colors.border },
  inRun: { paddingLeft: 20 },
  name: { flexShrink: 0, maxWidth: '50%' },
  summary: { flex: 1, minWidth: 0 },
  subject: { fontSize: 12.5, lineHeight: 18 },
  output: { gap: 6, paddingHorizontal: space.md, paddingTop: 9, paddingBottom: 10, borderTopWidth: 1, borderTopColor: colors.border },
  outputText: { fontSize: 12, lineHeight: 18.5 }
}))
