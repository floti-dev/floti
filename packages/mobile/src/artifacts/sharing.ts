import type { ArtifactShare, ArtifactShareLink, SharesState } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'

/** The links of an artifact, or null while it has none. */
export const linksOf = (state: SharesState | null, artifact: string): ArtifactShare | null =>
  state?.artifacts?.find((each) => each.artifact === artifact) ?? null

/** Whether there is a link, also while it is not up: its host makes it again. One that could not be made is none. */
export const isLink = (link: ArtifactShareLink | null | undefined): boolean => link != null && link.phase !== 'private'

export const isPublic = (state: SharesState | null, artifact: string): boolean => isLink(linksOf(state, artifact)?.public)

/** What a link that opens nothing says. */
export function saysOf(link: ArtifactShareLink | null | undefined, asking: boolean): string {
  if (!isLink(link)) return asking ? 'Sharing…' : (link?.problem ?? 'Not shared')
  return link?.phase === 'starting' ? 'Sharing…' : (link?.problem ?? 'Not available now. Trying again.')
}
