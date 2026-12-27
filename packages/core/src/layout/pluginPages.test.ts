import { describe, expect, it } from 'vitest'
import { PLUGIN_PAGES_MAX, pluginPageId, type PluginPage } from '../plugins/tabs'
import { paneId, type PaneRef } from './panes'
import { closePluginPage, frontPluginPage, keepPluginPage, placePluginPage, pluginPreview, retitlePluginSurface, showPluginPage, type PluginPagesRef } from './pluginPages'

const page = (id: string, title: string | null = null): PluginPage => ({ tab: 'view', params: { id }, title })
const pageId = (id: string): string => pluginPageId('trackr', page(id))
const EMPTY: PluginPagesRef = { kind: 'plugin-pages', plugin: 'trackr', pages: [], active: null }

/** Pages opened one after another, `+` before an id opening it to keep. */
const placed = (...steps: string[]): PluginPagesRef =>
  steps.reduce((strip, step) => placePluginPage(strip, page(step.replace('+', '')), step.startsWith('+')), EMPTY)
const opened = (...ids: string[]): PluginPagesRef => placed(...ids.map((id) => `+${id}`))

/** The pages by their ids in order, the front one marked with `*`. */
const pages = (strip: PluginPagesRef | null): string[] =>
  strip === null ? [] : strip.pages.map((each) => `${each === frontPluginPage(strip) ? '*' : ''}${String(each.params['id'])}`)

describe("a plugin's pages", () => {
  it('open at the end, in front', () => {
    expect(pages(opened('1', '2', '3'))).toEqual(['1', '2', '*3'])
  })

  it('come forward when open already with the same parameters, with the title asked for this time', () => {
    const again = placePluginPage(opened('1', '2'), page('1', 'First'), true)
    expect(pages(again)).toEqual(['*1', '2'])
    expect(again.pages[0]!.title).toBe('First')
    // No title this time keeps the one it has.
    expect(placePluginPage(again, page('1'), true).pages[0]!.title).toBe('First')
  })

  it('make room past the limit by letting go of the oldest one not in front', () => {
    const full = showPluginPage(opened(...Array.from({ length: PLUGIN_PAGES_MAX }, (_, index) => String(index))), pageId('0'))
    const more = pages(placePluginPage(full, page('new'), true))
    expect(more).toHaveLength(PLUGIN_PAGES_MAX)
    expect([more[0], more[1], more.at(-1)]).toEqual(['0', '2', '*new'])
  })

  it('switch, and one there is none of changes nothing', () => {
    const strip = opened('1', '2')
    expect(pages(showPluginPage(strip, pageId('1')))).toEqual(['*1', '2'])
    expect(showPluginPage(strip, pageId('9'))).toBe(strip)
  })

  it('close, handing the front to the one that slides into the place, and leave nothing with the last', () => {
    const closed = closePluginPage(showPluginPage(opened('1', '2', '3'), pageId('2')), pageId('2'))!
    expect(pages(closed)).toEqual(['1', '*3'])
    expect(pages(closePluginPage(closed, pageId('3')))).toEqual(['*1'])
    expect(pages(closePluginPage(opened('1', '2', '3'), pageId('1')))).toEqual(['2', '*3'])
    expect(closePluginPage(opened('1'), pageId('1'))).toBeNull()
  })

  it('take a title from the page that sets one, and a panel of one tab its own', () => {
    const strip = opened('1', '2')
    const named = retitlePluginSurface(strip, pageId('1'), 'Fix it')
    expect(named.pages.map(({ title }) => title)).toEqual(['Fix it', null])
    expect(pages(named)).toEqual(pages(strip))
    expect(retitlePluginSurface(named, pageId('1'), 'Fix it')).toBe(named)

    const item: PaneRef = { kind: 'plugin', plugin: 'sample', tab: 'item', params: {}, title: null }
    expect(retitlePluginSurface(item, paneId(item), 'Second item')).toEqual({ ...item, title: 'Second item' })
    expect(retitlePluginSurface(item, 'plugin:sample/other', 'No')).toBe(item)
  })
})

describe('a preview among them', () => {
  it('is replaced where it stands', () => {
    const strip = placed('+1', '2', '+3', '4')
    expect(pages(strip)).toEqual(['1', '*4', '3'])
    expect(pluginPreview(strip)).toBe(pageId('4'))
  })

  it('stays beside a page opened to keep, and is none once it is kept itself', () => {
    const strip = placed('1', '+2')
    expect(pages(strip)).toEqual(['1', '*2'])
    expect(pluginPreview(strip)).toBe(pageId('1'))
    expect(pluginPreview(placed('1', '+2', '1'))).toBe(pageId('1'))
    for (const kept of [placed('1', '+2', '+1'), showPluginPage(keepPluginPage(strip, pageId('1')), pageId('1'))]) {
      expect(pluginPreview(kept)).toBeNull()
      expect(pages(placePluginPage(kept, page('3'), false))).toEqual(['1', '2', '*3'])
    }
    expect(keepPluginPage(strip, pageId('2'))).toBe(strip)
  })

  it('is forgotten once it is gone, closed or let go to make room', () => {
    expect(pluginPreview(placePluginPage(closePluginPage(placed('1', '+2'), pageId('1'))!, page('3'), true))).toBeNull()
    const full = placed('0', ...Array.from({ length: PLUGIN_PAGES_MAX - 1 }, (_, index) => `+${String(index + 1)}`))
    expect(pluginPreview(full)).toBe(pageId('0'))
    expect(pluginPreview(placePluginPage(full, page('new'), true))).toBeNull()
  })
})
