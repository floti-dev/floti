import { expect, it } from 'vitest'
import { picturePart } from './artifactPicture'

it.each([
  ['a tall pane, across its width', { left: 100, top: 80, width: 700, height: 900 }, { x: 100, y: 80, width: 700, height: 500 }],
  ['a wide pane, from its left', { left: 305, top: 124, width: 1835, height: 1086 }, { x: 305, y: 124, width: 1520, height: 1086 }],
  ['too narrow a pane', { left: 0, top: 0, width: 300, height: 900 }, null],
  ['too low a pane', { left: 0, top: 0, width: 1800, height: 100 }, null]
])('takes a tile of %s', (_, rect, part) => {
  expect(picturePart(rect)).toEqual(part)
})
