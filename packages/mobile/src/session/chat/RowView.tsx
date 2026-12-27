import { ArtifactCard } from '../../artifacts/ArtifactCard'
import { memo, type ReactNode, use, useState, useSyncExternalStore } from 'react'
import { Pressable, useWindowDimensions, View } from 'react-native'
import Animated, { Easing, FadeInDown } from 'react-native-reanimated'
import { BackendMark, Icon } from '../../components/Icon'
import { StateDot } from '../../components/Marks'
import { Text } from '../../components/Text'
import { picturesOf } from '../../pictures/of'
import { Thumbs } from '../../pictures/Thumbs'
import { clockTime } from '../../hosts/home'
import { control, makeStyles, motion, radius, space } from '../../theme'
import { answeredWhat } from '../prompt'
import { AuthorContext } from './author'
import { CALLS, clip, OUTPUT, SAID, THOUGHT } from '../../../../core/src/chat/clip'
import type { Conversation } from '../../../../core/src/chat/conversation'
import { Counts, Files } from './DiffView'
import { countsSpoken, pathOf, totalOf, verbOf } from '../../../../core/src/chat/diff'
import { Expandable } from './Expandable'
import { FileText } from './FileText'
import { FolderContext } from './folder'
import { MarkdownView, Words } from './MarkdownView'
import { parse, take } from '../../../../core/src/chat/markdown'
import { More } from './More'
import { type Answered, type Row, startedSays, type ToolBlock } from '../../../../core/src/chat/rows'
import { fileOf, glyphOf, isPath, runSays } from '../../../../core/src/chat/summary'
import { StartedChild, StartedChildren } from './StartedChildren'
import { TodoCard } from './TodoCard'

const RISE = FadeInDown.duration(motion.quick)
  .easing(Easing.bezier(...motion.curve))
  .withInitialValues({ opacity: 0, transform: [{ translateY: 8 }] })

interface RowProps {
  row: Row
  conversation: Conversation
  /** Whether the agent's name is over it. */
  named: boolean
}

/** One row of the chat. One that has just come fades in and rises, once. */
export const RowView = memo(function RowView({ row, conversation, named }: RowProps) {
  const [entering] = useState(() => (conversation.enters(row.key) ? RISE : undefined))
  return (
    <Animated.View entering={entering}>
      {named && row.kind === 'text' && <Named at={row.block.at} />}
      {contentOf(row, conversation)}
      <RowPictures row={row} />
    </Animated.View>
  )
})

/** Who answers, and since when: nothing where that is not known. */
function Named({ at }: { at: number }) {
  const styles = useStyles()
  const author = use(AuthorContext)
  if (!author) return null
  return (
    <View style={styles.author}>
      <View style={styles.authorMark}>
        <BackendMark backend={author.backend} />
      </View>
      <Text size="secondary" numberOfLines={1} style={styles.authorName}>
        {author.name}
      </Text>
      <Text size="small" tone="fgSubtle">
        {clockTime(at, Date.now())}
      </Text>
    </View>
  )
}

/** The pictures of what the row stands for, under it, whether it is open or not. What the user says has its own in its bubble. */
function RowPictures({ row }: { row: Row }) {
  const styles = useStyles()
  if (row.kind === 'text' && row.block.kind === 'user') return null
  const pictures = picturesOf(row)
  if (pictures.length === 0) return null
  return (
    <View style={styles.pictures}>
      <Thumbs row={row.key} pictures={pictures} />
    </View>
  )
}

function contentOf(row: Row, conversation: Conversation) {
  switch (row.kind) {
    case 'text':
      return row.block.kind === 'user' ? <Said row={row} /> : textOf(row.block, conversation)
    case 'tools': {
      const [only] = row.tools
      return row.tools.length === 1 && only ? <ToolLine tool={only} /> : <ToolRun id={row.key} tools={row.tools} />
    }
    case 'edit':
      return <EditRow tool={row.tool} />
    case 'artifact':
      return <ArtifactCard {...row.artifact} />
    case 'started':
      return <StartedRow id={row.key} names={row.children} />
    case 'todos':
      return <TodoCard todos={row.calls.at(-1)?.todos ?? []} />
    case 'answered':
      return <AnsweredRow answered={row.answered} />
  }
}

function textOf({ id, kind, text }: Extract<Row, { kind: 'text' }>['block'], conversation: Conversation) {
  switch (kind) {
    case 'user':
      return null
    case 'assistant':
      return <Answer id={id} text={text} conversation={conversation} />
    case 'thinking':
      return <Thinking id={id} text={text} />
  }
}

/** Around what the user says, at the right: the pictures of it, and under them its words. Either can be alone. */
export function Bubble({ pictures, children }: { pictures?: ReactNode; children?: ReactNode }) {
  const styles = useStyles()
  return (
    <View style={styles.said}>
      <View style={styles.bubble}>
        {pictures}
        {children}
      </View>
    </View>
  )
}

function Said({ row }: { row: Extract<Row, { kind: 'text' }> }) {
  const { text } = row.block
  const pictures = picturesOf(row)
  const styles = useStyles()
  const [whole, setWhole] = useState(false)
  const start = clip(text, SAID)
  return (
    <Bubble pictures={pictures.length > 0 && <Thumbs row={row.key} pictures={pictures} />}>
      {text.trim() !== '' && (
        <View>
          <Text size="chat" selectable style={styles.saidText}>
            <Words text={whole ? text : start.text} />
          </Text>
          {!whole && start.more !== null && <More label={start.more} onPress={() => setWhole(true)} />}
        </View>
      )}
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
  return (
    <Expandable
      id={id}
      label="Thought"
      glyph="spark"
      head={
        <Text size="secondary" tone="fgMuted">
          Thought
        </Text>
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
  const { says: title, glyph } = runSays(tools)
  const state = running ? 'running' : failed > 0 ? `${failed} failed` : null
  return (
    <Expandable
      id={`run ${id}`}
      label={[title, names, state].filter(Boolean).join(', ')}
      glyph={glyph ?? 'layers'}
      head={
        <>
          <Text size="secondary" tone="fgMuted">
            {title}
          </Text>
          {glyph === null && (
            <Text size="secondary" numberOfLines={1} style={styles.subject}>
              {names}
            </Text>
          )}
          {running ? <State state="running" /> : failed > 0 && <State state="failed" count={failed} />}
        </>
      }
    >
      {() => <Calls tools={tools} />}
    </Expandable>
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
    <View style={styles.under}>
      {from > 0 && (
        <View style={styles.earlier}>
          <More
            label={`Show ${Math.min(CALLS, from)} earlier of ${from}`}
            onPress={() => setFirst(tools[Math.max(0, from - CALLS)]?.id)}
          />
        </View>
      )}
      {tools.slice(from).map((tool) => (
        <ToolLine key={tool.id} tool={tool} />
      ))}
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
    <Expandable
      id={id}
      label={[verb, what, countsSpoken(total), running ? 'running' : null].filter(Boolean).join(', ')}
      glyph="pencil"
      head={
        <>
          {/* Large text leaves a path no room beside the verb. */}
          <View style={[styles.edited, fontScale > 1.5 && styles.stacked]}>
            <Text size="secondary" tone="fgMuted">
              {verb}
            </Text>
            <FileText
              path={one === null || !only ? null : (only.movedTo ?? only.path)}
              size="secondary"
              numberOfLines={1}
              ellipsizeMode={one === null ? 'tail' : 'head'}
              style={styles.subject}
            >
              {what}
            </FileText>
          </View>
          <View style={styles.state}>
            <Counts added={total.added} removed={total.removed} />
            {running && <StateDot session={{ state: 'working' }} />}
          </View>
        </>
      }
    >
      {() => (
        <View style={styles.diffs}>
          <Files edits={edits} />
        </View>
      )}
    </Expandable>
  )
}

/** The child sessions the agent started: the one there is to go to, or a line that opens onto them. */
function StartedRow({ id, names }: { id: string; names: readonly string[] }) {
  const says = startedSays(names.length)
  const [only] = names
  if (names.length === 1 && only !== undefined) return <StartedChild name={only} says={says} />
  return (
    <Expandable
      id={`started ${id}`}
      label={says}
      glyph="children"
      head={
        <Text size="secondary" tone="fgMuted">
          {says}
        </Text>
      }
    >
      {() => <StartedChildren names={names} />}
    </Expandable>
  )
}

/** What the user allowed or denied from this phone. */
function AnsweredRow({ answered: { prompt, answer } }: { answered: Answered }) {
  const styles = useStyles()
  const denied = answer === 'deny'
  const verdict = denied ? 'Denied' : 'Allowed'
  const what = answeredWhat(prompt, use(FolderContext))
  return (
    <View accessible accessibilityLabel={`${verdict}, ${what}`} style={styles.answered}>
      <View style={styles.answeredMark}>
        <Icon name={denied ? 'close' : 'check'} size={16} tone={denied ? 'danger' : 'fgMuted'} />
      </View>
      <Text size="secondary" tone="fgMuted">
        {verdict}
      </Text>
      <Text
        size="secondary"
        numberOfLines={1}
        // Of a long path its file is what matters.
        ellipsizeMode={prompt.action === 'edit' ? 'middle' : 'tail'}
        style={styles.subject}
      >
        {what}
      </Text>
    </View>
  )
}

function ToolLine({ tool }: { tool: ToolBlock }) {
  const styles = useStyles()
  const { id, name, summary, state } = tool
  return (
    <Expandable
      id={id}
      label={[name, summary, state === 'done' ? null : state].filter(Boolean).join(', ')}
      glyph={glyphOf(name)}
      head={
        <>
          <Text size="secondary" tone="fgMuted" numberOfLines={1} style={styles.name}>
            {name}
          </Text>
          <FileText
            path={fileOf(tool)}
            size="secondary"
            numberOfLines={1}
            ellipsizeMode={isPath(summary) ? 'head' : 'tail'}
            style={styles.subject}
          >
            {summary}
          </FileText>
          {state !== 'done' && <State state={state} />}
        </>
      }
    >
      {() => <ToolOutput tool={tool} />}
    </Expandable>
  )
}

/** The mark of a call that runs or failed, with how many of a run's did. */
function State({ state, count }: { state: 'running' | 'failed'; count?: number }) {
  const styles = useStyles()
  return (
    <View style={styles.state}>
      <StateDot session={{ state: state === 'running' ? 'working' : 'error' }} />
      {count !== undefined && (
        <Text size="small" tone="danger">
          {`${count} failed`}
        </Text>
      )}
    </View>
  )
}

function ToolOutput({ tool }: { tool: ToolBlock }) {
  const { summary, state, output } = tool
  const styles = useStyles()
  const [whole, setWhole] = useState(false)
  const start = clip(output?.text ?? '', OUTPUT)
  const more = whole ? null : start.more
  return (
    <View style={styles.output}>
      {summary !== '' && (
        <FileText path={fileOf(tool)} mono tone="soft" selectable style={styles.outputText}>
          {summary}
        </FileText>
      )}
      {output === null ? (
        <Text size="small" tone="fgSubtle">
          {state === 'running' ? 'Still running' : 'No output'}
        </Text>
      ) : (
        <Text mono tone="fgMuted" selectable style={styles.outputText}>
          {whole ? output.text : start.text}
        </Text>
      )}
      {more !== null && <More label={more} onPress={() => setWhole(true)} />}
      {more === null && output?.truncated && (
        <Text size="small" tone="fgSubtle">
          Output shortened
        </Text>
      )}
    </View>
  )
}

/** The line of what the user says, which its bubble fits closer than an answer's. */
export const SAID_LINE = 23
/** How far what a line opens onto stands in: under its words. */
const UNDER = control.lead + control.leadGap

const useStyles = makeStyles(({ colors, fills }) => ({
  pictures: { paddingTop: space.sm },
  said: { alignItems: 'flex-end', paddingLeft: 50 },
  bubble: {
    maxWidth: '100%',
    gap: space.sm,
    paddingHorizontal: 15,
    paddingTop: 10,
    paddingBottom: 11,
    backgroundColor: colors.message,
    borderRadius: radius.bubble
  },
  saidText: { lineHeight: SAID_LINE },
  author: { flexDirection: 'row', alignItems: 'center', marginBottom: 5 },
  // Its mark stands at the text's edge, and its name where the lines' words begin.
  authorMark: { width: UNDER },
  authorName: { fontWeight: 600, flexShrink: 1, marginRight: space.md },
  under: { marginLeft: UNDER },
  thought: { marginLeft: UNDER, paddingBottom: space.md },
  answered: { minHeight: control.touch, flexDirection: 'row', alignItems: 'center', gap: 5 },
  answeredMark: { width: UNDER - 5, paddingLeft: 1 },
  earlier: { paddingBottom: space.sm },
  name: { flexShrink: 0, maxWidth: '50%' },
  subject: { flexShrink: 1, minWidth: 0, fontWeight: 500 },
  edited: { flexShrink: 1, minWidth: 0, flexDirection: 'row', alignItems: 'center', gap: 5 },
  stacked: { flexDirection: 'column', alignItems: 'stretch', gap: 0 },
  state: { flexDirection: 'row', alignItems: 'center', gap: 6, marginLeft: 7 },
  diffs: { overflow: 'hidden', marginBottom: space.sm, borderRadius: radius.island, backgroundColor: fills.faint },
  output: { gap: 6, marginLeft: UNDER, paddingBottom: space.md },
  outputText: { fontSize: 12, lineHeight: 18 }
}))
