import type { ConversationBlock, Welcome } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { Row } from './rows'

/** One picture of a chat: where the host finds it, and its size in pixels where the record tells. */
export interface PictureOf {
  readonly blockId: string
  readonly index: number
  readonly width?: number | undefined
  readonly height?: number | undefined
}

/** The pictures of a row's blocks, in their order. */
export function picturesOf(row: Row): readonly PictureOf[] {
  switch (row.kind) {
    case 'text':
      return inBlock(row.block)
    case 'tools':
    case 'started':
      return row.tools.flatMap(inBlock)
    case 'edit':
    case 'artifact':
      return inBlock(row.tool)
    case 'todos':
      return row.calls.flatMap(inBlock)
    case 'answered':
      return []
  }
}

function inBlock({ id, pictures = [] }: ConversationBlock): readonly PictureOf[] {
  return pictures.map(({ width, height }, index) => ({ blockId: id, index, width, height }))
}

/** Whether a host takes pictures: from 4.19 on. */
export function hostTakesPictures({ protocol: { major, minor } }: Pick<Welcome, 'protocol'>): boolean {
  return major > 4 || (major === 4 && minor >= 19)
}
