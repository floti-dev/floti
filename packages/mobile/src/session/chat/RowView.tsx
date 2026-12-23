import { memo, type ReactNode, use, useState, useSyncExternalStore } from 'react'
import { Pressable, useWindowDimensions, View } from 'react-native'
import Animated, { Easing, FadeInDown } from 'react-native-reanimated'
import { Icon } from '../../components/Icon'
import { Text } from '../../components/Text'
import { picturesOf } from '../../pictures/of'
import { Thumbs } from '../../pictures/Thumbs'
import { makeStyles, motion, radius, space } from '../../theme'
import { Glyph, type GlyphName } from '../Glyph'
import { answeredWhat } from '../prompt'
import { clip, type Limit } from './clip'
import type { Conversation } from './conversation'
import { Counts, Files } from './DiffView'
import { countsSpoken, pathOf, totalOf, verbOf } from './diff'
import { Expandable } from './Expandable'
import { FolderContext } from './folder'
import { MarkdownView } from './MarkdownView'
import { parse, take } from './markdown'
import { More } from './More'
import type { Answered, Row, ToolBlock } from './rows'
import { isPath } from './summary'
import { TodoCard } from './TodoCard'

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
  return <Animated.View entering={entering}>
      {contentOf(row, conversation)}
      <RowPictures row={row} />
    </Animated.View>
})

/** The pictures of what the row stands for, under it, whether it is open or not. */
function RowPictures({ row }: { row: Row }) {
  const styles = useStyles()
  const pictures = picturesOf(row)
  if (pictures.length === 0) return null
  const said = row.kind === 'text' && row.block.kind === 'user'
  const alone = row.kind === 'text' && row.block.text.trim() === ''
  return (
    <View style={!alone && styles.pictures}>
      <Thumbs row={row.key} pictures={pictures} atEnd={said} />
    </View>
  )
}

function contentOf(row: Row, conversation: Conversation) {
  switch (row.kind) {
    case 'text':
      return textOf(row.block, conversation)
    case 'tools': {
      const [only] = row.tools
      return row.tools.length === 1 && only ? <ToolRow tool={only} /> : <ToolRun id={row.key} tools={row.tools} />
    }
    case 'edit':
      return <EditRow tool={row.tool} />
    case 'todos':
      return <TodoCard todos={row.calls.at(-1)?.todos ?? []} />
    case 'answered':
      return <AnsweredRow answered={row.answered} />
  }
}

function textOf({ id, kind, text }: Extract<Row, { kind: 'text' }>['block'], conversation: Conversation) {
  switch (kind) {
    case 'user':
      // A message can be pictures alone.
      return text.trim() === '' ? null : <Said text={text} />
    case 'assistant':
      return <Answer id={id} text={text} conversation={conversation} />
    case 'thinking':
      return <Thinking id={id} text={text} />
  }
}

/** The most of each shown before the rest is asked for. */
const SAID: Limit = { lines: 24, characters: 1_600 }
const THOUGHT: Limit = { lines: 40, characters: 3_000 }
const OUTPUT: Limit = { lines: 40, characters: 4_000 }
/** The most calls of a run shown before earlier ones are asked for, and how many come each time. */
const CALLS = 30

/** Around what the user says, at the right. */
export function Bubble({ children }: { children: ReactNode }) {
  const styles = useStyles()
  return (
    <View style={styles.said}>
      <View style={styles.bubble}>{children}</View>
    </View>
  )
}

function Said({ text }: { text: string }) {
  const styles = useStyles()
  const [whole, setWhole] = useState(false)
  const start = clip(text, SAID)
  return (
    <Bubble>
      <Text selectable style={styles.saidText}>
        {whole ? text : start.text}
      </Text>
      {!whole && start.more !== null && <More label={start.more} onPress={() => setWhole(true)} />}
    </Bubble>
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
      {() => <Thought text={text} />}
    </Expandable>
  )
}

function Thought({ text }: { text: string }) {
  const styles = useStyles()
  const [whole, setWhole] = useState(false)
  const start = clip(text, THOUGHT)
  return (
    <View style={styles.thought}>
      <Text size="secondary" tone="fgMuted" selectable>
        {whole ? text : start.text}
      </Text>
      {!whole && start.more !== null && <More label={start.more} onPress={() => setWhole(true)} />}
    </View>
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
        {() => <Calls tools={tools} />}
      </Expandable>
    </View>
  )
}

/** The calls of a run, from its latest. */
function Calls({ tools }: { tools: readonly ToolBlock[] }) {
  const styles = useStyles()
  const latest = Math.max(0, tools.length - CALLS)
  // By its id: a run grows at both ends.
  const [first, setFirst] = useState(tools[latest]?.id)
  const found = tools.findIndex(({ id }) => id === first)
  const from = found < 0 ? latest : found
  return (
    <>
      {from > 0 && (
        <View style={[styles.line, styles.earlier]}>
          <More
            label={`Show ${Math.min(CALLS, from)} earlier of ${from}`}
            onPress={() => setFirst(tools[Math.max(0, from - CALLS)]?.id)}
          />
        </View>
      )}
      {tools.slice(from).map((tool) => (
        <View key={tool.id} style={styles.line}>
          <ToolLine tool={tool} inRun />
        </View>
      ))}
    </>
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

/** A call that changed files, which opens onto their diffs. */
function EditRow({ tool: { id, state, edits = [] } }: { tool: ToolBlock }) {
  const styles = useStyles()
  const { fontScale } = useWindowDimensions()
  const folder = use(FolderContext)
  const verb = verbOf(edits)
  const total = totalOf(edits)
  const [only] = edits
  const one = edits.length === 1 && only ? pathOf(only, folder) : null
  const what = one ?? `${edits.length} files`
  const running = state === 'running'
  return (
    <View style={styles.tool}>
      <Expandable
        id={id}
        label={[verb, what, countsSpoken(total), running ? 'running' : null].filter(Boolean).join(', ')}
        head={
          <>
            <Glyph name="pencil" />
            {/* Large text leaves a path no room beside the verb. */}
            <View style={[styles.edited, fontScale > 1.5 && styles.stacked]}>
              <Text size="secondary" tone="fgMuted">
                {verb}
              </Text>
              {one === null ? (
                <Text size="small" tone="fgMuted" numberOfLines={1} style={styles.what}>
                  {what}
                </Text>
              ) : (
                <Text mono numberOfLines={1} ellipsizeMode="head" style={[styles.what, styles.subject]}>
                  {what}
                </Text>
              )}
            </View>
            <Counts added={total.added} removed={total.removed} />
            {running && <State text="running" bad={false} />}
          </>
        }
      >
        {() => (
          <View style={styles.line}>
            <Files edits={edits} />
          </View>
        )}
      </Expandable>
    </View>
  )
}

/** What the user allowed or denied from this phone. */
function AnsweredRow({ answered: { prompt, answer } }: { answered: Answered }) {
  const styles = useStyles()
  const denied = answer === 'deny'
  const verdict = denied ? 'Denied' : 'Allowed'
  const what = answeredWhat(prompt, use(FolderContext))
  return (
    <View accessible accessibilityLabel={`${verdict}, ${what.text}`} style={styles.answered}>
      <Icon name={denied ? 'close' : 'check'} size={15} tone={denied ? 'danger' : 'success'} />
      <Text size="small" tone="fgMuted">
        {verdict}
      </Text>
      <Text
        size="small"
        tone="fgSubtle"
        mono={what.mono}
        numberOfLines={1}
        // Of a long path its file is what matters.
        ellipsizeMode={prompt.action === 'edit' ? 'middle' : 'tail'}
        style={[styles.summary, what.mono && styles.subject]}
      >
        {`· ${what.text}`}
      </Text>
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
          <Text
            mono
            numberOfLines={1}
            ellipsizeMode={isPath(summary) ? 'head' : 'tail'}
            style={[styles.summary, styles.subject]}
          >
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

function ToolOutput({ tool: { summary, state, output } }: { tool: ToolBlock }) {
  const styles = useStyles()
  const [whole, setWhole] = useState(false)
  const start = clip(output?.text ?? '', OUTPUT)
  const more = whole ? null : start.more
  return (
    <View style={styles.output}>
      {summary !== '' && (
        <Text mono selectable style={styles.outputText}>
          {summary}
        </Text>
      )}
      {output === null ? (
        <Text size="meta" tone="fgSubtle">
          {state === 'running' ? 'Still running' : 'No output'}
        </Text>
      ) : (
        <Text mono tone="fgMuted" selectable style={styles.outputText}>
          {whole ? output.text : start.text}
        </Text>
      )}
      {more !== null && <More label={more} onPress={() => setWhole(true)} />}
      {more === null && output?.truncated && (
        <Text size="meta" tone="fgSubtle">
          Output shortened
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
  pictures: { paddingTop: space.sm },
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
  answered: { minHeight: 24, flexDirection: 'row', alignItems: 'center', gap: 7 },
  inRun: { paddingLeft: 20 },
  earlier: { paddingLeft: 20, paddingBottom: space.sm, paddingTop: space.xs },
  name: { flexShrink: 0, maxWidth: '50%' },
  summary: { flex: 1, minWidth: 0 },
  edited: { flex: 1, minWidth: 0, flexDirection: 'row', alignItems: 'center', gap: 9 },
  stacked: { flexDirection: 'column', alignItems: 'stretch', gap: 0 },
  what: { flexShrink: 1, minWidth: 0 },
  subject: { fontSize: 12.5, lineHeight: 18 },
  output: { gap: 6, paddingHorizontal: space.md, paddingTop: 9, paddingBottom: 10, borderTopWidth: 1, borderTopColor: colors.border },
  outputText: { fontSize: 12, lineHeight: 18.5 }
}))
