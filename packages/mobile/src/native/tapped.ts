import { push } from '../../modules/push/src'

/** The link of a notification that was tapped on an iPhone, once. It waits there until the app can open it. */
export const tapped = (): string | null => push?.tapped?.() ?? null

/** Says when there is one, until it is told to stop. */
export function onTapped(hear: () => void): () => void {
  const listening = push?.tapped && push.addListener('opened', hear)
  return () => listening?.remove()
}
