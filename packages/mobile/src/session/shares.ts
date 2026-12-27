import type { Share, ShareSource, SharesState } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { localLink } from '../pages/pages'
import type { HostSession } from '../runtime/types'

/** A server a session runs, and its links while it is shared. A host before protocol 4.29 says nothing of a public one. */
export interface ServerShare extends Pick<Share, 'phase' | 'address' | 'public'> {
  readonly session: number
  readonly port: number
}

/** What each says beside its port. */
export const SHARE_WORDS: Readonly<Record<Share['phase'], string>> = {
  private: 'Not shared',
  stopped: 'Not shared',
  debugger: 'Not shared',
  refused: 'Refuses its link',
  starting: 'Sharing…',
  shared: 'Shared',
  failed: 'Could not be shared'
}

/** What a server's row in the menu says: that it is public before anything else. */
export const wordOf = ({ phase, public: link }: ServerShare): string => (link?.address ? 'Public' : SHARE_WORDS[phase])

/** The servers of session `id` and of those under it, by port. A debugger's is never shared, so it is left out. */
export function serversOf(state: SharesState | null, sessions: readonly HostSession[], id: number): ServerShare[] {
  if (!state) return []
  const family = new Set([id])
  // Each pass takes one more generation, so it ends whatever order they come in.
  for (let size = 0; size !== family.size; ) {
    size = family.size
    for (const session of sessions) if (session.parentId !== null && family.has(session.parentId)) family.add(session.id)
  }
  return state.shares
    .flatMap(({ source, phase, address, public: link }) =>
      isPort(source) && phase !== 'debugger' && family.has(source.session)
        ? [{ session: source.session, port: source.port, phase, address, ...(link === undefined ? {} : { public: link }) }]
        : []
    )
    .sort((a, b) => a.port - b.port || a.session - b.session)
}

/** Where the phone opens a page of the computer's own at `address`, or null while its server is not shared. */
export function linkTo(state: SharesState | null, address: string): string | null {
  const page = localLink(address)
  const share = page && state?.shares.find(({ source }) => isPort(source) && source.port === page.port)
  const link = share && ((share.phase === 'shared' ? share.address : null) ?? share.public?.address)
  if (!link) return null
  const { pathname, search, hash } = new URL(address)
  return new URL(`${pathname}${search}${hash}`, link).href
}

/** A newer host may share more than ports. */
const isPort = ({ kind }: ShareSource): boolean => kind === 'sessionPort'
