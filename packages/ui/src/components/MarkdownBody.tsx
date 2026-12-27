import type { JSX, MouseEvent } from 'react'
import { useLayoutEffect, useMemo, useRef } from 'react'
import type { RenderedMarkdown } from '@floti/core'
import { cn } from '../lib/cn'
import { tagHue } from '../lib/hues'
import { ListIcon } from './icons'
import { type NoteStart, useLinkCard } from './LinkCard'

/** Where in what it opens a link goes. */
export interface LinkPlace {
  /** A heading, by its anchor or its text. */
  heading: string | null
  line: number | null
  isFolder: boolean
}

/**
 * The rendered document.
 *
 * `dangerouslySetInnerHTML` is doing what it says, and the reason it is
 * acceptable is upstream: this string was produced by `rehype-sanitize` in the
 * main process over a schema that is GitHub's, and the renderer never evaluates
 * any of it. What the renderer *does* own is the click handling - a link to a
 * file is an `<a>` with a data attribute and no destination, so navigation
 * happens here or not at all.
 *
 * Every rendered note goes through it, so there is one set of typography, one
 * shiki wrapper and one answer to "what does a table look like".
 *
 * What differs between its uses is named rather than forked: where a folder is
 * not a vault, no `onOpenPath` is passed and a link to a file is inert;
 * and `toc` is off where the pane is a column beside a list rather than a
 * page.
 */
export function MarkdownBody({
  path,
  rendered,
  stale = false,
  compact = false,
  toc: wantsToc = true,
  highlight = null,
  goTo = null,
  surface = 'content',
  gutter,
  onOpenPath,
  onReadStart,
  onBrokenLink,
  onOpenExternal
}: {
  path: string
  rendered: RenderedMarkdown | null
  stale?: boolean
  compact?: boolean
  /**
   * The horizontal gutter, as a class. Given where the pane above this has a
   * gutter of its own to line up with: a body four pixels to the right of the
   * title it belongs to reads as a rendering mistake, and four pixels is
   * exactly what `px-6` under a `px-5` header produces.
   */
  gutter?: string
  /** A contents column, where there is both something to list and room for it. */
  toc?: boolean
  /** A term to mark and scroll to - the search hit a document was opened from. */
  highlight?: string | null
  /** The heading a link opened it at, scrolled to once for each object. */
  goTo?: { heading: string } | null
  /** Which pane this is, so a driver can tell two rendered bodies apart. */
  surface?: 'content'
  /** Omitted where `[[wikilinks]]` mean nothing, which makes them inert. */
  onOpenPath?: ((path: string, place: LinkPlace) => void) | undefined
  /** Reads the start of a note a link leads to, for the card over it. Omitted, a link has none. */
  onReadStart?: ((path: string) => Promise<NoteStart | null>) | undefined
  /** A link to nothing was pressed: `why` says so. */
  onBrokenLink?: ((why: string) => void) | undefined
  onOpenExternal: (url: string) => void
}): JSX.Element {
  const bodyRef = useRef<HTMLDivElement>(null)
  const scrollRef = useRef<HTMLDivElement>(null)

  const toc = useMemo(
    () =>
      wantsToc
        ? (rendered?.headings ?? []).filter((heading) => heading.depth >= 2 && heading.depth <= 3)
        : [],
    [rendered, wantsToc]
  )

  // **Memoised on the string, and it is load-bearing.** React re-applies
  // `dangerouslySetInnerHTML` when the *object* it is handed differs, not when
  // the markup does, so a fresh `{ __html }` per render rebuilt the body on
  // every render of anything above it - and took the search marks the effect
  // below lays into it with them. A note opened from a text search in a busy
  // folder lost its marks within a second.
  const markup = useMemo(() => ({ __html: rendered?.html ?? '' }), [rendered?.html])

  // Scroll back to the top when a different document arrives. Without this a
  // note opened from halfway down another one starts halfway down itself. The
  // same one rendered again - its links resolved, its file changed - stays
  // where the reader is.
  const wentTo = useRef<object | null>(null)
  useLayoutEffect(() => {
    scrollRef.current?.scrollTo({ top: 0 })
    wentTo.current = null
  }, [path])

  /**
   * Marks the term the document was opened from, and scrolls to it.
   *
   * Done over text nodes rather than by rewriting the HTML: the string has
   * already been rendered, and a search-and-replace on markup would match
   * inside attributes and tag names. A TreeWalker sees only text.
   *
   * A document rendered again is marked again and scrolled to no second time.
   */
  const scrolledTo = useRef<string | null>(null)
  useLayoutEffect(() => {
    const root = bodyRef.current
    if (!root || highlight === null) return
    const needle = highlight.trim().toLowerCase()
    if (needle.length < 2) return

    const walker = root.ownerDocument.createTreeWalker(root, NodeFilter.SHOW_TEXT)
    const targets: Text[] = []
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const value = node.nodeValue ?? ''
      if (value.toLowerCase().includes(needle)) targets.push(node as Text)
      if (targets.length >= 200) break
    }

    let first: HTMLElement | null = null
    for (const node of targets) {
      const value = node.nodeValue ?? ''
      const fragment = root.ownerDocument.createDocumentFragment()
      let at = 0
      for (;;) {
        const found = value.toLowerCase().indexOf(needle, at)
        if (found < 0) break
        if (found > at) fragment.append(value.slice(at, found))
        const mark = root.ownerDocument.createElement('mark')
        mark.className = 'md-hit'
        mark.textContent = value.slice(found, found + needle.length)
        fragment.append(mark)
        first ??= mark
        at = found + needle.length
      }
      if (at < value.length) fragment.append(value.slice(at))
      node.replaceWith(fragment)
    }
    const opened = `${path}\u0000${needle}`
    if (first === null || scrolledTo.current === opened) return
    scrolledTo.current = opened
    first.scrollIntoView({ block: 'center' })
  }, [path, rendered?.html, highlight])

  useLayoutEffect(() => {
    if (goTo === null || rendered === null || wentTo.current === goTo) return
    wentTo.current = goTo
    const asked = goTo.heading.toLowerCase()
    const found = rendered.headings.find(({ slug, text }) => slug === asked || text.toLowerCase() === asked)
    if (found) bodyRef.current?.querySelector(`[data-heading="${CSS.escape(found.slug)}"]`)?.scrollIntoView({ block: 'start' })
  }, [goTo, rendered])

  const { on, card } = useLinkCard(onReadStart, markup)

  const onClick = (event: MouseEvent<HTMLDivElement>): void => {
    const target = event.target as HTMLElement | null
    const anchor = target?.closest('a')
    if (!anchor) return

    const linked = anchor.getAttribute('data-wikilink-path')
    if (linked !== null) {
      event.preventDefault()
      const line = Number(anchor.getAttribute('data-wikilink-line'))
      onOpenPath?.(linked, {
        heading: anchor.getAttribute('data-wikilink-heading'),
        line: line > 0 ? line : null,
        isFolder: anchor.hasAttribute('data-wikilink-folder')
      })
      return
    }
    if (anchor.hasAttribute('data-wikilink-broken')) {
      event.preventDefault()
      onBrokenLink?.(`${anchor.title}.`)
      return
    }

    const href = anchor.getAttribute('href') ?? ''
    if (href.startsWith('#')) {
      event.preventDefault()
      const slug = href.slice(1).toLowerCase()
      const heading = bodyRef.current?.querySelector(`[data-heading="${CSS.escape(slug)}"]`)
      heading?.scrollIntoView({ block: 'start' })
      return
    }
    if (/^https?:|^mailto:/i.test(href)) {
      event.preventDefault()
      onOpenExternal(href)
    }
  }

  if (rendered === null) {
    return (
      <div className="min-w-0 flex-1 px-8 py-6">
        <p className="text-secondary text-fg-subtle">Rendering&hellip;</p>
      </div>
    )
  }

  return (
    <div
      ref={scrollRef}
      data-content-scroll
      className="min-w-0 flex-1 overflow-y-auto overscroll-contain"
    >
      <div className={cn('flex gap-8 py-6', gutter ?? (compact ? 'px-6' : 'px-8'))}>
        <div
          ref={bodyRef}
          data-content-body
          data-markdown-surface={surface}
          // The path the painted HTML belongs to. A driver clicking through a
          // hundred notes has to know the body it is reading is the one it
          // asked for and not the one still on screen from the click before.
          data-content-path={path}
          onClick={onClick}
          {...on}
          className={cn('markdown min-w-0 flex-1 select-text', stale && 'opacity-70 transition-opacity')}
          dangerouslySetInnerHTML={markup}
        />
        {card}

        {/* A contents column, but only when there is both something to list and
            room to list it. Below 1280px the pane is narrow enough that the
            measure and a sidebar cannot both have their width. */}
        {toc.length >= 3 && !compact && (
          <nav
            aria-label="Contents"
            data-content-toc={toc.length}
            // Bounded and scrollable: a fifty-section document has a contents
            // list taller than the window, and a `sticky` element taller than
            // its viewport stops being sticky.
            className="sticky top-6 hidden h-fit max-h-[calc(100vh-11rem)] w-52 shrink-0 overflow-y-auto overscroll-contain xl:block"
          >
            <p className="flex items-center gap-1.5 px-2 pb-1.5 text-label text-fg-muted">
              <ListIcon width={14} height={14} />
              Contents
            </p>
            <ol>
              {toc.map((heading) => (
                <li key={heading.slug}>
                  <button
                    type="button"
                    onClick={() =>
                      bodyRef.current
                        ?.querySelector(`[data-heading="${CSS.escape(heading.slug)}"]`)
                        ?.scrollIntoView({ block: 'start' })
                    }
                    className={cn(
                      'block w-full truncate rounded-small py-1 pr-2 text-left text-meta text-fg-subtle',
                      'transition-colors hover:bg-fill-faint hover:text-fg active:bg-fill',
                      heading.depth === 2 ? 'pl-2' : 'pl-5'
                    )}
                    title={heading.text}
                  >
                    {heading.text}
                  </button>
                </li>
              ))}
            </ol>
          </nav>
        )}
      </div>
    </div>
  )
}

/**
 * The frontmatter, as a header rather than as the first eight lines of the file.
 *
 * Shared for the same reason the body is. In a note `type`, `date` and `tags`
 * are what it is filed under; in a `SKILL.md` `description` is the field that
 * decides whether the skill is ever selected. Both are the same thing - the
 * metadata a reader needs without scrolling - and neither should ever be raw
 * YAML on screen.
 *
 * Each tag is a palette tag (DESIGN.md "The categorical palette"): its hue
 * comes from its text, so `#floti` is one colour in every note, pane and run,
 * and the `#` and the words stay what tells two tags apart.
 */
export function FrontmatterChips({
  fields,
  count
}: {
  fields: RenderedMarkdown['frontmatter']['fields']
  /** Overrides the count a driver reads, where a pane shows a subset. */
  count?: number
}): JSX.Element | null {
  if (fields.length === 0) return null
  return (
    <div
      data-frontmatter-chips={count ?? fields.length}
      className="flex flex-wrap items-center gap-x-3 gap-y-1.5"
    >
      {fields.map((chip) =>
        chip.key === 'tags' ? (
          chip.values.map((value) => {
            const { hue, className } = tagHue(value)
            return (
              <span
                key={`tag-${value}`}
                data-chip="tags"
                data-hue={hue}
                className={cn('rounded-full px-2 py-px text-meta', className)}
              >
                #{value}
              </span>
            )
          })
        ) : (
          <span
            key={chip.key}
            data-chip={chip.key}
            title={`${chip.key}: ${chip.value}`}
            className="flex max-w-[22rem] items-baseline gap-1.5 text-meta"
          >
            <span className="shrink-0 text-fg-subtle">
              {chip.key}
            </span>
            <span className="min-w-0 truncate text-fg-muted">{chip.value}</span>
          </span>
        )
      )}
    </div>
  )
}
