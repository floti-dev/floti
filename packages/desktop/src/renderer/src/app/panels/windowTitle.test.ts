import { expect, it } from 'vitest'
import { arrangementOf, floatPanel, openPanel, paneId, sessionRef, zoomPanel, type PanelRef } from '@floti/core/types'
import { layoutMap, titleParts } from './windowTitle'

it('names a session in its project, a group, and the panel that is zoomed', () => {
  const session = { name: 'Clip editor', project: 'cove-web' }
  expect(titleParts({ group: null, session, zoomed: null })).toEqual(['cove-web', 'Clip editor'])
  expect(titleParts({ group: null, session, zoomed: 'Clip editor' })).toEqual(['cove-web', 'Clip editor'])
  expect(titleParts({ group: null, session, zoomed: 'trim.ts' })).toEqual(['cove-web', 'Clip editor', 'trim.ts'])
  expect(titleParts({ group: null, session: { name: 'Floti', project: 'floti' }, zoomed: null })).toEqual(['Floti'])
  expect(titleParts({ group: 'Morning', session: null, zoomed: 'Clip editor' })).toEqual(['Morning', 'Clip editor'])
  expect(titleParts({ group: null, session: null, zoomed: null })).toEqual([])
})

it('maps each panel where it stands, the one that floats last', () => {
  const file: PanelRef = { kind: 'file', root: '/work', path: '/work/a.ts' }
  const page: PanelRef = { kind: 'browser', page: 1 }
  const maker = sessionRef(1)
  const three = openPanel(openPanel(arrangementOf(maker), file, { maker, keep: true }), page, { maker, keep: true })
  const at = { x: 0.2, y: 0.2, width: 0.5, height: 0.5 }
  const map = layoutMap(zoomPanel(floatPanel(three, paneId(page), at), paneId(file)))
  expect(map.map(({ zoomed, floats }) => [zoomed, floats])).toEqual([[false, false], [true, false], [false, true]])
  expect(map[1]!.at).toEqual({ x: 0.5, y: 0, width: 0.5, height: 1 })
  expect(map[2]!.at).toEqual(at)
})
