import { beforeEach, expect, it, vi } from 'vitest'
import { bridge } from '../bridge.testkit'
import { followDrag } from './followDrag'

vi.mock('../bridge', () => import('../bridge.testkit'))
beforeEach(() => bridge.reset())

/** jsdom's own drag events say nothing of where the pointer goes. */
const drag = (type: string, relatedTarget: Element | null = null): void =>
  void document.body.dispatchEvent(new MouseEvent(type, { bubbles: true, relatedTarget }))

it('says when the pointer leaves the window and comes back, until the drag ends', () => {
  const end = followDrag(window)
  drag('dragover')
  drag('dragleave', document.head)
  drag('dragleave')
  drag('dragenter')
  drag('dragleave')
  end()
  end()
  drag('dragenter')
  expect(bridge.sent('panelWindow:drag').map(({ at }) => at)).toEqual(['start', 'outside', 'inside', 'outside', 'end'])
})
