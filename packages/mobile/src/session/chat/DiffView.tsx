import { use, useState } from 'react'
import { useWindowDimensions, View } from 'react-native'
import type { FileEdit } from '../../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Text } from '../../components/Text'
import { makeStyles, space } from '../../theme'
import { DIFF_LINES } from '../../../../core/src/chat/clip'
import { countsSpoken, type DiffLine, type LineCounts, linesOf, pathOf } from '../../../../core/src/chat/diff'
import { FileText } from './FileText'
import { FolderContext } from './folder'
import { More } from './More'

/** How many lines were added and removed. */
export function Counts({ added, removed }: LineCounts) {
  const styles = useStyles()
  return (
    <View accessible accessibilityLabel={countsSpoken({ added, removed })} style={styles.counts}>
      <Text size="small" tone="success">{`+${added}`}</Text>
      <Text size="small" tone="danger">{`−${removed}`}</Text>
    </View>
  )
}

/** Each file that was changed, with its diff. */
export function Files({ edits }: { edits: readonly FileEdit[] }) {
  const styles = useStyles()
  const folder = use(FolderContext)
  return edits.map((edit, index) => (
    // One call can change a file twice.
    <View key={index}>
      <View style={styles.file}>
        <FileText path={edit.movedTo ?? edit.path} mono size="meta" selectable style={styles.path}>
          {pathOf(edit, folder)}
        </FileText>
        <Counts added={edit.added} removed={edit.removed} />
      </View>
      <Diff edit={edit} />
    </View>
  ))
}

/** One file's changed lines. A long one wraps, so nothing scrolls sideways. */
export function Diff({ edit }: { edit: FileEdit }) {
  const styles = useStyles()
  const { fontScale } = useWindowDimensions()
  const [whole, setWhole] = useState(false)
  const lines = linesOf(edit)
  const left = whole ? 0 : Math.max(0, lines.length - DIFF_LINES)
  const last = lines.reduce((most, { number }) => Math.max(most, number ?? 0), 0)
  // Without numbers there is no column for them.
  const numbers = last === 0 ? 0 : Math.max(30, String(last).length * DIGIT + 10) * Math.max(1, fontScale)
  return (
    <View style={styles.diff}>
      {(left > 0 ? lines.slice(0, DIFF_LINES) : lines).map((line, index) => (
        <Line key={index} line={line} numbers={numbers} sign={16 * Math.max(1, fontScale)} />
      ))}
      {left > 0 && (
        <More label={`Show ${left} more ${left === 1 ? 'line' : 'lines'}`} onPress={() => setWhole(true)} style={styles.end} />
      )}
      {left === 0 && edit.truncated && (
        <Text size="small" tone="fgMuted" style={styles.end}>
          Diff cut. The whole change is on the computer.
        </Text>
      )}
    </View>
  )
}

/** How wide a digit of the diff is, in dp. */
const DIGIT = 7.1

const SIGNS = { added: '+', removed: '−', same: '' } as const
const SPOKEN = { added: 'Added', removed: 'Removed', same: '' } as const

function Line({ line: { kind, number, text }, numbers, sign }: { line: DiffLine; numbers: number; sign: number }) {
  const styles = useStyles()
  if (kind === 'place') {
    return (
      <Text mono size="meta" tone="fgMuted" style={styles.place}>
        {text}
      </Text>
    )
  }
  return (
    <View
      accessible
      accessibilityLabel={[SPOKEN[kind], number, text].filter((part) => part !== null && part !== '').join(' ')}
      style={[styles.line, numbers === 0 && styles.bare, kind === 'added' && styles.added, kind === 'removed' && styles.removed]}
    >
      {numbers > 0 && (
        <Text mono tone="fgMuted" style={[styles.code, styles.number, { width: numbers }]}>
          {number}
        </Text>
      )}
      <Text mono tone={kind === 'added' ? 'success' : 'danger'} style={[styles.code, styles.sign, { width: sign }]}>
        {SIGNS[kind]}
      </Text>
      <Text mono tone={kind === 'same' ? 'fgMuted' : 'fg'} style={[styles.code, styles.text]}>
        {text}
      </Text>
    </View>
  )
}

const useStyles = makeStyles(({ tints }) => ({
  counts: { flexDirection: 'row', gap: 3, flexShrink: 0 },
  file: {
    flexDirection: 'row',
    justifyContent: 'space-between',
    gap: 10,
    paddingTop: space.sm,
    paddingHorizontal: space.md,
    paddingBottom: 2
  },
  path: { flexShrink: 1, minWidth: 0 },
  diff: { paddingTop: space.xs, paddingBottom: 6 },
  place: { paddingVertical: 3, paddingHorizontal: space.md },
  line: { flexDirection: 'row', paddingRight: 10 },
  bare: { paddingLeft: 6 },
  added: { backgroundColor: tints.added },
  removed: { backgroundColor: tints.removed },
  code: { fontSize: 12, lineHeight: 18 },
  number: { textAlign: 'right', paddingRight: space.xs },
  sign: { textAlign: 'center' },
  text: { flex: 1, minWidth: 0 },
  end: { paddingTop: 6, paddingHorizontal: space.md }
}))
