import type { ConversationBlock } from '../../../../../crates/floti-protocol/generated/floti-protocol.generated'

export type ToolBlock = Extract<ConversationBlock, { kind: 'tool' }>
type TextBlock = Exclude<ConversationBlock, { kind: 'tool' }>

/** One row of the chat: a block, or a run of tool calls with nothing said between them. */
export type Row =
  | { readonly kind: 'text'; readonly key: string; readonly block: TextBlock }
  | { readonly kind: 'tools'; readonly key: string; readonly tools: readonly ToolBlock[] }

/**
 * The rows of `blocks`. A row of `before` that is still the same is that very
 * object, and a run that grew at either end keeps its key.
 */
export function rowsOf(blocks: readonly ConversationBlock[], before: readonly Row[]): readonly Row[] {
  const held = new Map<string, Row>()
  for (const row of before) {
    if (row.kind === 'text') held.set(row.block.id, row)
    else for (const tool of row.tools) held.set(tool.id, row)
  }
  const rows: Row[] = []
  let run: ToolBlock[] = []
  const endRun = () => {
    if (run.length === 0) return
    rows.push(runOf(run, held))
    run = []
  }
  for (const block of blocks) {
    if (block.kind === 'tool') {
      run.push(block)
      continue
    }
    endRun()
    const same = held.get(block.id)
    rows.push(same?.kind === 'text' && same.block === block ? same : { kind: 'text', key: block.id, block })
  }
  endRun()
  return rows
}

function runOf(tools: readonly ToolBlock[], held: ReadonlyMap<string, Row>): Row {
  const known = tools.map(({ id }) => held.get(id)).find((row) => row?.kind === 'tools')
  if (known?.kind !== 'tools') return { kind: 'tools', key: (tools[0] as ToolBlock).id, tools }
  const same = known.tools.length === tools.length && known.tools.every((tool, index) => tool === tools[index])
  return same ? known : { kind: 'tools', key: known.key, tools }
}
