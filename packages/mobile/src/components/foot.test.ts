import { expect, it } from 'vitest'
import { control, TOUCH } from '../theme/tokens'
import { FOOT_FADE, tabFoot, underBar } from './foot'

it.each([
  ['gestures', 24, 28],
  ['three buttons', 48, 52],
  ['nothing of its own there', 0, 16]
])('the bar stands clear of the foot of a phone with %s', (_, bottom, under) => {
  expect(underBar(bottom)).toBe(under)
})

it('a list ends with room for its last row over the bar and its fade', () => {
  for (const bottom of [0, 24, 48]) {
    expect(tabFoot(bottom) - underBar(bottom) - control.bar).toBe(FOOT_FADE.above)
  }
  // The fade is over before the foot of the bar, so nothing shows under it.
  expect(FOOT_FADE.over).toBeLessThan(FOOT_FADE.above + control.bar)
})

it('leaves the tabs the height that a touch needs', () => {
  expect(control.bar - 2 * control.barInset).toBeGreaterThanOrEqual(TOUCH)
})
