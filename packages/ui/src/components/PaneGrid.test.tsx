import type { JSX } from 'react'
import { fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { PaneNode } from '@floti/core/types'
import { PANES_MOVED_EVENT } from '../lib/paneGeometry'
import { floatsOver } from '../lib/floating'
import { PaneGrid, type FloatingPane } from './PaneGrid'

const ROW: PaneNode = { axis: 'row', children: [{ group: 1 }, { group: 2 }], sizes: [0.5, 0.5] }

/** The box every pane is placed in: jsdom lays nothing out, so its size is given. */
let width = 1006
let height = 600
/** jsdom has no pointer capture; Chromium always does. */
let capture: ReturnType<typeof vi.fn>

beforeEach(() => {
  width = 1006
  height = 600
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(() => width)
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockImplementation(() => height)
  capture = vi.fn()
  Object.defineProperty(HTMLElement.prototype, 'setPointerCapture', { value: capture, configurable: true })
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe(): void {}
      disconnect(): void {}
    }
  )
})

afterEach(() => {
  delete (HTMLElement.prototype as Partial<HTMLElement>).setPointerCapture
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

function panesFor(root: PaneNode): Map<number, JSX.Element> {
  const ids: number[] = []
  const walk = (node: PaneNode): void => {
    if ('axis' in node) node.children.forEach(walk)
    else ids.push(node.group)
  }
  walk(root)
  return new Map(ids.map((id) => [id, <section key={id} aria-label={`pane ${String(id)}`} />]))
}

function renderGrid(root: PaneNode, onResize = vi.fn(), maximized: number | null = null) {
  const onResizing = vi.fn()
  const grid = (tree: PaneNode, max: number | null) => (
    <PaneGrid root={tree} maximized={max} gap={6} panes={panesFor(tree)} onResize={onResize} onResizing={onResizing} />
  )
  const view = render(grid(root, maximized))
  return {
    ...view,
    onResize,
    onResizing,
    slot: (id: number) => view.container.querySelector<HTMLElement>(`[data-pane-slot="${String(id)}"]`)!,
    rerenderWith: (next: PaneNode, nextMax: number | null = null) => view.rerender(grid(next, nextMax))
  }
}

describe('PaneGrid with no gap', () => {
  it('gives the line between two panes a pixel of its own, so nothing painted over a pane covers it', () => {
    const { container } = render(
      <PaneGrid root={ROW} maximized={null} gap={0} panes={panesFor(ROW)} onResize={vi.fn()} onResizing={vi.fn()} />
    )
    expect(screen.getByRole('separator').style.width).toBe('1px')
    const [left, right] = [...container.querySelectorAll<HTMLElement>('[data-pane-slot]')]
    expect(parseFloat(right!.style.left) - parseFloat(left!.style.left) - parseFloat(left!.style.width)).toBeCloseTo(1)
  })
})

describe('PaneGrid', () => {
  it('places every pane and a divider in each gutter, in pixels, and says it has', () => {
    const moved = vi.fn()
    window.addEventListener(PANES_MOVED_EVENT, moved)
    const { slot } = renderGrid(ROW)
    window.removeEventListener(PANES_MOVED_EVENT, moved)

    expect(slot(1).style).toMatchObject({ left: '0px', top: '0px', width: '500px', height: '600px' })
    expect(slot(2).style).toMatchObject({ left: '506px', width: '500px' })
    const divider = screen.getByRole('separator')
    expect(divider.getAttribute('aria-orientation')).toBe('vertical')
    expect(divider.style).toMatchObject({ left: '500px', width: '6px' })
    expect(moved).toHaveBeenCalled()
  })

  it('stands a column’s divider on its side', () => {
    renderGrid({ axis: 'column', children: [{ group: 1 }, { group: 2 }], sizes: [0.5, 0.5] })
    expect(screen.getByRole('separator').getAttribute('aria-orientation')).toBe('horizontal')
  })

  it('never remounts a pane when the tree is split around it', () => {
    const { slot, rerenderWith } = renderGrid(ROW)
    const second = slot(2)
    const inside = second.firstElementChild

    rerenderWith({
      axis: 'row',
      children: [{ group: 1 }, { axis: 'column', children: [{ group: 2 }, { group: 3 }], sizes: [0.5, 0.5] }],
      sizes: [0.5, 0.5]
    })

    expect(slot(2)).toBe(second)
    expect(slot(2).firstElementChild).toBe(inside)
    expect(slot(2).style).toMatchObject({ top: '0px', height: '297px' })
    expect(slot(3).style).toMatchObject({ top: '303px', height: '297px' })
  })

  it('moves the boxes with the pointer and writes the shares once, on release', () => {
    const { slot, onResize } = renderGrid(ROW)
    const divider = screen.getByRole('separator')

    fireEvent.pointerDown(divider, { button: 0, pointerId: 1, clientX: 503 })
    fireEvent.pointerMove(window, { buttons: 1, clientX: 603 })
    fireEvent.pointerMove(window, { buttons: 1, clientX: 703 })

    expect(slot(1).style.width).toBe('700px')
    expect(slot(2).style).toMatchObject({ left: '706px', width: '300px' })
    expect(onResize).not.toHaveBeenCalled()

    fireEvent.pointerUp(window)
    expect(onResize).toHaveBeenCalledTimes(1)
    expect(onResize.mock.calls[0]![0]).toEqual([])
    expect(onResize.mock.calls[0]![1][0]).toBeCloseTo(0.7)
  })

  it('keeps a drag going through a new copy of the same tree, and through a change elsewhere', () => {
    const { slot, rerenderWith, onResize } = renderGrid(ROW)
    fireEvent.pointerDown(screen.getByRole('separator'), { button: 0, pointerId: 1, clientX: 503 })
    fireEvent.pointerMove(window, { buttons: 1, clientX: 603 })

    // The settings write after a drop comes back as a new object, same panes.
    rerenderWith(JSON.parse(JSON.stringify(ROW)) as PaneNode)
    expect(slot(1).style.width).toBe('600px')
    // A pane split elsewhere: the divider being held is still the root's.
    rerenderWith({
      axis: 'row',
      children: [{ group: 1 }, { axis: 'column', children: [{ group: 2 }, { group: 3 }], sizes: [0.5, 0.5] }],
      sizes: [0.5, 0.5]
    })
    fireEvent.pointerMove(window, { buttons: 1, clientX: 703 })
    expect(slot(1).style.width).toBe('700px')

    fireEvent.pointerUp(window)
    expect(onResize).toHaveBeenCalledTimes(1)
    expect(onResize.mock.calls[0]![1][0]).toBeCloseTo(0.7)
  })

  it('ends a drag whose divider has gone', () => {
    const { rerenderWith, onResize, onResizing } = renderGrid(ROW)
    fireEvent.pointerDown(screen.getByRole('separator'), { button: 0, pointerId: 1, clientX: 503 })
    fireEvent.pointerMove(window, { buttons: 1, clientX: 603 })
    rerenderWith({ group: 1 })
    expect(onResizing).toHaveBeenLastCalledWith(false)
    expect(document.body.style.cursor).toBe('')
    fireEvent.pointerUp(window)
    expect(onResize).not.toHaveBeenCalled()
  })

  it('captures the pointer, so a drag over a page in another process stays with the divider', () => {
    renderGrid(ROW)
    const divider = screen.getByRole('separator')
    fireEvent.pointerDown(divider, { button: 0, pointerId: 7, clientX: 503 })
    expect(capture).toHaveBeenCalledWith(7)
    expect(capture.mock.contexts[0]).toBe(divider)
  })

  it('says a drag has begun on the press and is over on the release, so the browser views stand down for it', () => {
    const { onResizing } = renderGrid(ROW)
    fireEvent.pointerDown(screen.getByRole('separator'), { button: 0, pointerId: 1, clientX: 503 })
    expect(onResizing.mock.calls).toEqual([[true]])
    fireEvent.pointerMove(window, { buttons: 1, clientX: 603 })
    fireEvent.pointerUp(window)
    expect(onResizing.mock.calls).toEqual([[true], [false]])
  })

  it('ends a drag cancelled by the system, and one whose grid goes', () => {
    const { onResize, onResizing, unmount } = renderGrid(ROW)
    fireEvent.pointerDown(screen.getByRole('separator'), { button: 0, pointerId: 1, clientX: 503 })
    fireEvent.pointerMove(window, { buttons: 1, clientX: 603 })
    fireEvent.pointerCancel(window)
    expect(onResizing.mock.calls).toEqual([[true], [false]])
    expect(onResize).toHaveBeenCalledTimes(1)

    fireEvent.pointerDown(screen.getByRole('separator'), { button: 0, pointerId: 1, clientX: 603 })
    unmount()
    expect(onResizing.mock.calls).toEqual([[true], [false], [true], [false]])
  })

  it('stops a pane at its minimum, and writes nothing for a press that never moved', () => {
    const { slot, onResize } = renderGrid(ROW)
    const divider = screen.getByRole('separator')

    fireEvent.pointerDown(divider, { button: 0, pointerId: 1, clientX: 503 })
    fireEvent.pointerMove(window, { buttons: 1, clientX: 5 })
    expect(slot(1).style.width).toBe('200px')
    fireEvent.pointerUp(window)
    expect(onResize).toHaveBeenCalledTimes(1)

    fireEvent.pointerDown(divider, { button: 0, pointerId: 1, clientX: 203 })
    fireEvent.pointerUp(window)
    expect(onResize).toHaveBeenCalledTimes(1)
  })

  it('takes a move with no button held as a release outside the window', () => {
    const { onResize } = renderGrid(ROW)
    fireEvent.pointerDown(screen.getByRole('separator'), { button: 0, pointerId: 1, clientX: 503 })
    fireEvent.pointerMove(window, { buttons: 1, clientX: 553 })
    fireEvent.pointerMove(window, { buttons: 0, clientX: 600 })
    expect(onResize).toHaveBeenCalledTimes(1)
    fireEvent.pointerMove(window, { buttons: 1, clientX: 700 })
    expect(onResize).toHaveBeenCalledTimes(1)
  })

  it('shares a split evenly on a double-click', () => {
    const { onResize } = renderGrid({ axis: 'row', children: [{ group: 1 }, { group: 2 }, { group: 3 }], sizes: [0.2, 0.3, 0.5] })
    fireEvent.doubleClick(screen.getAllByRole('separator')[1]!)
    expect(onResize).toHaveBeenCalledWith([], [1 / 3, 1 / 3, 1 / 3])
  })

  it('draws a maximized pane over the whole box and no other', () => {
    const { container } = renderGrid(ROW, vi.fn(), 2)
    expect(container.querySelectorAll('[data-pane-slot]')).toHaveLength(1)
    expect(container.querySelector<HTMLElement>('[data-pane-slot="2"]')!.style).toMatchObject({
      left: '0px',
      width: '1006px'
    })
    expect(screen.queryByRole('separator')).toBeNull()
  })
})

describe('a floating pane', () => {
  const OVER: FloatingPane = { id: 3, at: { x: 0.25, y: 0.25, width: 0.5, height: 0.5 }, page: 9 }
  function float(floating: readonly FloatingPane[] = [OVER], maximized: number | null = null) {
    width = 1000
    height = 600
    const [onFloated, onResizing, onPress] = [vi.fn(), vi.fn(), vi.fn()]
    const panes = new Map(
      [1, 2, 3].map((id) => [
        id,
        <section key={id}>
          <header data-float-handle={id === 3 || undefined} onClick={onPress}>{`head ${String(id)}`}</header>
          <p>{`body ${String(id)}`}</p>
        </section>
      ])
    )
    const grid = (panesOver: readonly FloatingPane[]) => (
      <PaneGrid root={ROW} maximized={maximized} gap={0} panes={panes} floating={panesOver} onResize={vi.fn()} onFloated={onFloated} onResizing={onResizing} />
    )
    const view = render(grid(floating))
    const slot = view.container.querySelector<HTMLElement>('[data-pane-slot="3"]')
    const at = () => ['left', 'top', 'width', 'height'].map((side) => parseFloat(slot!.style.getPropertyValue(side)))
    return { ...view, onFloated, onResizing, onPress, slot, at, rerenderWith: (next: readonly FloatingPane[]) => view.rerender(grid(next)) }
  }

  it('is drawn over the others, covers the pages under it and not its own, and nothing once it is gone', () => {
    const { at, slot, rerenderWith, unmount } = float()
    expect(at()).toEqual([250, 150, 500, 300])
    expect(Number(slot!.style.zIndex)).toBeGreaterThan(10)
    const under = { x: 0, y: 100, width: 400, height: 100 }
    expect([floatsOver(under, 1), floatsOver(under, 9)]).toEqual([true, false])
    rerenderWith([])
    expect(floatsOver(under, 1)).toBe(false)
    rerenderWith([OVER])
    unmount()
    expect(floatsOver(under, 1)).toBe(false)
  })

  it('is moved by its handle, written once as it is let go, and not by a press that stays or one on what it shows', () => {
    const { at, onFloated, onResizing } = float()
    fireEvent.pointerDown(screen.getByText('body 3'), { button: 0, clientX: 300, clientY: 200 })
    fireEvent.pointerMove(window, { buttons: 1, clientX: 400, clientY: 200 })
    fireEvent.pointerDown(screen.getByText('head 3'), { button: 0, clientX: 300, clientY: 200 })
    fireEvent.pointerMove(window, { buttons: 1, clientX: 301, clientY: 200 })
    fireEvent.pointerUp(window)
    expect(at()).toEqual([250, 150, 500, 300])
    expect(onFloated).not.toHaveBeenCalled()
    expect(onResizing).not.toHaveBeenCalledWith(true)

    fireEvent.pointerDown(screen.getByText('head 3'), { button: 0, clientX: 300, clientY: 200 })
    fireEvent.pointerMove(window, { buttons: 1, clientX: 350, clientY: 140 })
    expect(at()).toEqual([300, 90, 500, 300])
    expect(onFloated).not.toHaveBeenCalled()
    fireEvent.pointerUp(window)
    expect(onFloated).toHaveBeenCalledExactlyOnceWith(3, { x: 0.3, y: 0.15, width: 0.5, height: 0.5 })
    expect(onResizing.mock.calls.slice(-2)).toEqual([[true], [false]])
  })

  it('is sized by its edges and corners', () => {
    const { container, onFloated } = float()
    fireEvent.pointerDown(container.querySelector('[data-float-edge="right bottom"]')!, { button: 0, clientX: 750, clientY: 450 })
    fireEvent.pointerMove(window, { buttons: 1, clientX: 850, clientY: 510 })
    fireEvent.pointerUp(window)
    expect(onFloated).toHaveBeenCalledExactlyOnceWith(3, { x: 0.25, y: 0.25, width: 0.6, height: 0.6 })
  })

  it('lets go when it closes under the pointer', () => {
    const { rerenderWith, onFloated, onResizing } = float()
    fireEvent.pointerDown(screen.getByText('head 3'), { button: 0, clientX: 300, clientY: 200 })
    fireEvent.pointerMove(window, { buttons: 1, clientX: 350, clientY: 140 })
    rerenderWith([])
    fireEvent.pointerUp(window)
    expect(onResizing).toHaveBeenLastCalledWith(false)
    expect(onFloated).not.toHaveBeenCalled()
  })

  it('keeps its element as it is lifted, and is not drawn under a pane that fills the grid', () => {
    const { container, rerenderWith } = float([])
    const two = container.querySelector('[data-pane-slot="2"]')
    rerenderWith([OVER])
    expect(container.querySelector('[data-pane-slot="2"]')).toBe(two)
    expect(container.querySelector('[data-pane-floating]')).not.toBeNull()
    expect(float([OVER], 1).slot).toBeNull()
  })
})
