import { within } from '@floti/core/chat'
import { keyOf } from './paths'

/** The deepest of `known` that is the folder `path` or has it in it, whose tree shows it, or null for none. */
export function folderRoot(path: string, known: readonly string[]): string | null {
  return known
    .filter((root) => keyOf(root) === keyOf(path) || within(path, root) !== path)
    .reduce<string | null>((most, root) => (most !== null && most.length >= root.length ? most : root), null)
}
