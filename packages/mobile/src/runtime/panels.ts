import type { KeptGroups, KeptPanel, KeptPanels, PanelOwner } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { Cell } from './store'
import type { HostPanels } from './types'

/** Names whose panels they are. */
export const ownerKey = (owner: PanelOwner): string =>
  owner.kind === 'group' ? `group ${owner.group}` : `session ${owner.session}`

const NONE: HostPanels = { owners: new Map(), groups: null }

/** The panels and groups a host keeps, as it lists them. A host before 4.31 has none. */
export class PanelList {
  readonly shown = new Cell<HostPanels>(NONE)

  /** The host gave its panels. A session it does not name keeps those it was last told to have. */
  told({ owners }: KeptPanels): void {
    const now = new Map<string, readonly KeptPanel[]>(this.shown.get().owners)
    for (const { owner, panels } of owners) now.set(ownerKey(owner), panels)
    this.shown.set({ ...this.shown.get(), owners: now })
  }

  toldGroups({ groups }: KeptGroups): void {
    this.shown.set({ ...this.shown.get(), groups })
  }

  /** It is another computer from here on, or one that keeps none. */
  startOver(): void {
    if (this.shown.get() !== NONE) this.shown.set(NONE)
  }
}
