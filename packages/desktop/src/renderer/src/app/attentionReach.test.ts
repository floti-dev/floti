import { renderHook } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { floatsOver, overlayOpen } from '@floti/ui'
import { stackWidth, useStackFloats } from './attentionReach'

describe('how wide the attention stack may be', () => {
  it('is no wider than the room left of the panes, so a browser view never cuts a toast off', () => {
    expect(stackWidth(312, 1280)).toBe(300)
    expect(stackWidth(420, 1280)).toBe(408)
  })

  it('is limited by the window alone when the sidebar is hidden or the panes are not drawn', () => {
    expect(stackWidth(null, 1280)).toBe(1264)
    expect(stackWidth(null, 300)).toBe(284)
  })

  it('stays inside a narrow window and never goes negative', () => {
    expect(stackWidth(312, 200)).toBe(184)
    expect(stackWidth(10, 1280)).toBe(0)
  })
})

describe('a stack over the panels', () => {
  it('stands down only the pages under it, and is no overlay that keeps the keys from the panels', () => {
    const element = document.createElement('div')
    element.getBoundingClientRect = () => new DOMRect(8, 600, 300, 100)
    const { rerender } = renderHook(({ active }) => useStackFloats({ current: element }, active), { initialProps: { active: true } })
    expect(floatsOver({ x: 0, y: 0, width: 500, height: 720 })).toBe(true)
    expect(floatsOver({ x: 500, y: 0, width: 500, height: 720 })).toBe(false)
    expect(overlayOpen()).toBe(false)
    rerender({ active: false })
    expect(floatsOver({ x: 0, y: 0, width: 500, height: 720 })).toBe(false)
  })
})
