import { expect, it } from 'vitest'
import type { KeptPanel, PanelOwner } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { ownerKey, PanelList } from './panels'

const panel = (id: number): KeptPanel => ({
  id,
  shows: { kind: 'file', path: `/work/${id}.ts` },
  maker: null,
  kept: false,
  openedAt: '2026-12-01T10:00:00Z',
  session: null
})
const a: PanelOwner = { kind: 'session', session: 'a' }
const b: PanelOwner = { kind: 'session', session: 'b' }

it('leaves the panels of one the host does not name as they are, and takes away those it says are gone', () => {
  const list = new PanelList()
  const of = (owner: PanelOwner) => list.shown.get().owners.get(ownerKey(owner))?.map(({ id }) => id)
  list.told({ owners: [{ owner: a, panels: [panel(1)] }, { owner: b, panels: [panel(2)] }] })
  list.told({ owners: [{ owner: b, panels: [] }] })
  expect([of(a), of(b)]).toEqual([[1], []])
  list.startOver()
  expect(of(a)).toBeUndefined()
})
