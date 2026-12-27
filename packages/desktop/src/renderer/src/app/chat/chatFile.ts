import { wholePath, within } from '@floti/core/chat'
import { parentOf } from '../files/paths'

/**
 * The file a session's chat names, and the folder its panel reads it from: the
 * session's own, or else the deepest its host knows that holds it, or else the
 * one it stands in.
 */
export async function chatFile(named: string, folder: string, scopes: () => Promise<ReadonlyArray<{ path: string }>>): Promise<{ root: string; path: string }> {
  const path = wholePath(named, folder)
  const isIn = (root: string): boolean => within(path, root) !== path
  if (isIn(folder)) return { root: folder, path }
  const holding = (await scopes().catch(() => [])).filter(({ path: root }) => isIn(root)).sort((a, b) => b.path.length - a.path.length)
  return { root: holding[0]?.path ?? parentOf(path), path }
}
