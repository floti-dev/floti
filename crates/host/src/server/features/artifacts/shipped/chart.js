/* global customElements, document, HTMLElement, MutationObserver, ResizeObserver */
/**
 * <floti-chart>: a bar, line or area chart of the CSV inside it, for an
 * artifact's page. The first column names the points; each further one is a
 * series, named by the first row.
 *
 *   <floti-chart type="bar" title="Time by step" unit="min">
 *   Step,Before,After
 *   Install,2.3,0.5
 *   </floti-chart>
 *
 * Attributes: `type` (`bar`, `line` or `area`), `title`, `unit`, `stacked` and
 * `height` in pixels. `--c1` to `--c8` set the series' colors. It draws again
 * when its text, its attributes or its width change, takes its ink from the
 * page's text color, and loads nothing.
 */
;(() => {
  const FONT = 12
  const GAP = 2
  const MAX_BAR = 32
  const MAX_SERIES = 8
  const LIGHT = ['#257de0', '#f47230', '#00b894', '#f2a600', '#ee7fac', '#008a17', '#6a4ce2', '#ec4647']
  const DARK = ['#338ced', '#e76624', '#00a888', '#d28e05', '#e24d8b', '#0aac23', '#9887ef', '#eb6263']
  const vars = (colors) => colors.map((color, at) => `--d${at + 1}:${color}`).join(';')
  const STYLE = `
    :host { display: block; position: relative; ${vars(LIGHT)} }
    @media (prefers-color-scheme: dark) { :host { ${vars(DARK)} } }
    .title { font-weight: 600; margin-bottom: 8px }
    .legend { display: flex; flex-wrap: wrap; gap: 4px 16px; margin-bottom: 8px; font-size: 13px }
    .legend span, .tip div { display: flex; align-items: center; gap: 6px }
    i { flex: none; width: 10px; height: 10px; border-radius: 3px }
    svg { display: block; width: 100%; overflow: visible; touch-action: pan-y; border-radius: 4px }
    svg:focus-visible { outline: 2px solid; outline-offset: 4px }
    text { font-size: ${FONT}px; fill: currentColor; font-variant-numeric: tabular-nums }
    .soft { fill-opacity: .68 }
    .grid { stroke: currentColor; stroke-opacity: .13 }
    .zero { stroke: currentColor; stroke-opacity: .35 }
    .at { fill: currentColor; fill-opacity: .06 }
    .at-line { stroke: currentColor; stroke-opacity: .4 }
    .tip { position: absolute; top: 0; left: 0; z-index: 1; padding: 6px 10px; border-radius: 8px;
      border: 1px solid color-mix(in srgb, CanvasText 18%, Canvas); background: Canvas; color: CanvasText;
      font-size: 13px; line-height: 1.5; white-space: nowrap; pointer-events: none }
    .tip b { font-weight: 600; margin-left: auto; padding-left: 12px; font-variant-numeric: tabular-nums }
    .tip[hidden] { display: none }
    .numbers { position: absolute; top: 0; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%) }`

  /** The cells of `text`'s lines; a cell in double quotes may hold commas. */
  const cells = (text) =>
    text
      .split('\n')
      .filter((line) => line.trim())
      .map((line) =>
        line
          .split(/,(?=(?:[^"]*"[^"]*")*[^"]*$)/)
          .map((cell) => cell.trim().replace(/^"(.*)"$/, '$1').replaceAll('""', '"'))
      )

  /** `cell` as a number, or null for one that holds none: a gap. */
  const number = (cell) => {
    const plain = (cell ?? '').replace(/[,\s$€£%]/g, '').replace('−', '-')
    return plain === '' || !Number.isFinite(Number(plain)) ? null : Number(plain)
  }

  /** The points and series of a chart's CSV. A first row with no number in it names the series. */
  const read = (text) => {
    const rows = cells(text)
    const named = rows.length > 0 && rows[0].slice(1).every((cell) => number(cell) === null)
    const names = named ? rows.shift() : []
    const count = Math.max(0, ...rows.map((row) => row.length - 1))
    return {
      labels: rows.map((row) => row[0]),
      series: Array.from({ length: count }, (_, at) => ({
        name: names[at + 1] ?? '',
        values: rows.map((row) => number(row[at + 1]))
      }))
    }
  }

  /** Round steps from at or below `low` to at or above `high`. */
  const ticks = (low, high) => {
    const rough = (high - low || Math.abs(high) || 1) / 4
    const power = 10 ** Math.floor(Math.log10(rough))
    const step = [1, 2, 2.5, 5, 10].find((times) => times * power >= rough * 0.999) * power
    const first = Math.floor(low / step + 1e-9)
    const last = Math.max(first + 1, Math.ceil(high / step - 1e-9))
    return Array.from({ length: last - first + 1 }, (_, at) => Number(((first + at) * step).toPrecision(12)))
  }

  /** About how wide `text` is drawn; near enough to keep labels apart. */
  const width = (text) => [...text].reduce((sum, char) => sum + (char > '\u2e80' ? FONT : FONT * 0.56), 0)

  const svg = (name, attributes = {}, text) => {
    const node = document.createElementNS('http://www.w3.org/2000/svg', name)
    for (const [key, value] of Object.entries(attributes)) node.setAttribute(key, value)
    if (text !== undefined) node.textContent = text
    return node
  }

  const html = (name, className, ...children) => {
    const node = document.createElement(name)
    if (className) node.className = className
    node.append(...children)
    return node
  }

  const color = (at) => `var(--c${at + 1}, var(--d${at + 1}))`

  const swatch = (at) => {
    const node = html('i')
    node.style.background = color(at)
    return node
  }

  /** A bar from `base` to `end` along one axis, its far corners `round`. */
  const bar = (across, thick, base, end, sideways, round) => {
    const length = Math.abs(end - base)
    const r = round ? Math.min(4, thick / 2, length) : 0
    const away = Math.sign(end - base) || 1
    const point = (a, b) => (sideways ? `${b} ${a}` : `${a} ${b}`)
    return (
      `M${point(across, base)}L${point(across, end - away * r)}Q${point(across, end)} ${point(across + r, end)}` +
      `L${point(across + thick - r, end)}Q${point(across + thick, end)} ${point(across + thick, end - away * r)}` +
      `L${point(across + thick, base)}Z`
    )
  }

  class Chart extends HTMLElement {
    connectedCallback() {
      if (!this.shadowRoot) this.attachShadow({ mode: 'open' })
      // A script that runs before the page is read meets an element with no text yet.
      if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', () => this.draw(), { once: true })
      }
      this.changes ??= new MutationObserver(() => this.draw())
      this.changes.observe(this, { attributes: true, characterData: true, childList: true, subtree: true })
      this.sizes ??= new ResizeObserver(() => {
        if (this.clientWidth !== this.drawn) this.draw()
      })
      this.sizes.observe(this)
      this.draw()
    }

    disconnectedCallback() {
      this.changes.disconnect()
      this.sizes.disconnect()
    }

    /** `value` with its unit: `$1,200`, `37%`, `4.2 min`. */
    say(value, compact = false) {
      if (value === null) return '–'
      const unit = this.getAttribute('unit') ?? ''
      const text = Math.abs(value).toLocaleString('en', {
        maximumFractionDigits: compact && Math.abs(value) >= 1e4 ? 1 : 2,
        notation: compact && Math.abs(value) >= 1e4 ? 'compact' : 'standard'
      })
      const sign = value < 0 ? '−' : ''
      if (/^[$€£¥]$/.test(unit)) return sign + unit + text
      return sign + text + (unit.length > 1 ? `\u00a0${unit}` : unit)
    }

    draw() {
      const wide = this.clientWidth
      if (!wide || !this.isConnected) return
      this.drawn = wide
      const { labels, series } = read(this.textContent)
      const type = this.getAttribute('type') ?? 'bar'
      const title = this.getAttribute('title') ?? ''
      const problem = !['bar', 'line', 'area'].includes(type)
        ? `A chart's type is bar, line or area, not ${type}.`
        : series.length === 0
          ? 'This chart has no numbers: write CSV inside it.'
          : series.length > MAX_SERIES
            ? `A chart shows at most ${MAX_SERIES} series; this one has ${series.length}.`
            : ''
      const parts = [html('style', '', STYLE)]
      if (title) parts.push(html('div', 'title', title))
      if (problem) {
        this.shadowRoot.replaceChildren(...parts, html('div', '', problem))
        return
      }
      if (series.length > 1) {
        parts.push(html('div', 'legend', ...series.map(({ name }, at) => html('span', '', swatch(at), name))))
      }

      const stacked = this.hasAttribute('stacked') && type !== 'line' && series.length > 1
      // Where each value starts and ends: from zero, or on what is stacked under it.
      const spans = series.map(({ values }) => values.map((value) => (value === null ? null : [0, value])))
      if (stacked) {
        labels.forEach((_, point) => {
          const top = { up: 0, down: 0 }
          for (const span of spans) {
            const value = span[point]?.[1] ?? 0
            const side = value < 0 ? 'down' : 'up'
            span[point] = [top[side], (top[side] += value)]
          }
        })
      }
      const ends = spans.flat().flatMap((span) => (span ? [span[1]] : []))
      if (type !== 'line') ends.push(0)
      const scale = ends.length > 0 ? ticks(Math.min(...ends), Math.max(...ends)) : [0, 1]
      const plan = { wide, type, labels, series, spans, stacked, scale }

      const longest = Math.max(...labels.map(width))
      const fits = longest + 10 <= (wide - 48) / labels.length
      const picture = svg('svg', { role: 'img', tabindex: 0 })
      picture.setAttribute('aria-label', title || `${type} chart`)
      const across = type === 'bar' && !fits && longest > 8 * FONT * 0.56
      const spot = across ? this.rows(picture, plan) : this.columns(picture, plan)
      parts.push(picture, this.follow(picture, plan, spot), this.table(plan))
      this.shadowRoot.replaceChildren(...parts)
    }

    /** Draws upright bars, lines or areas; answers where point `at` is. */
    columns(picture, plan) {
      const { wide, type, labels, series, spans, stacked, scale } = plan
      const tall = Number(this.getAttribute('height')) || (wide < 520 ? 200 : 260)
      const left = Math.max(...scale.map((tick) => width(this.say(tick, true)))) + 10
      const [top, right, bottom] = [18, wide - 6, tall - 28]
      const y = (value) => bottom - ((value - scale[0]) / (scale.at(-1) - scale[0])) * (bottom - top)
      const bars = type === 'bar'
      const count = labels.length
      const band = (right - left) / (bars ? count : Math.max(1, count - 1))
      const x = (at) => (bars ? left + (at + 0.5) * band : count === 1 ? (left + right) / 2 : left + at * band)
      picture.setAttribute('viewBox', `0 0 ${wide} ${tall}`)
      picture.setAttribute('height', tall)

      for (const tick of scale) {
        const line = { x1: left, x2: right, y1: y(tick), y2: y(tick) }
        picture.append(svg('line', { ...line, class: tick === 0 ? 'zero' : 'grid' }))
        picture.append(
          svg('text', { x: left - 10, y: y(tick) + 4, 'text-anchor': 'end', class: 'soft' }, this.say(tick, true))
        )
      }
      const every = Math.max(1, Math.ceil((Math.max(...labels.map(width)) + 10) / band))
      labels.forEach((label, at) => {
        if (at % every !== 0) return
        const half = width(label) / 2
        const middle = Math.min(Math.max(x(at), half), wide - half)
        picture.append(svg('text', { x: middle, y: tall - 5, 'text-anchor': 'middle', class: 'soft' }, label))
      })

      const mark = svg('g')
      picture.append(mark)
      if (bars) {
        const side = stacked ? 1 : series.length
        const thick = Math.max(1, Math.min(MAX_BAR, (band * 0.76 - (side - 1) * GAP) / side))
        const start = (at) => x(at) - (side * thick + (side - 1) * GAP) / 2
        const said = series.length === 1 && series[0].values.every((value) => width(this.say(value, true)) <= band - 6)
        spans.forEach((points, of) =>
          points.forEach((span, at) => {
            if (!span || span[0] === span[1]) return
            const from = start(at) + (stacked ? 0 : of * (thick + GAP))
            picture.append(this.bar(of, from, thick, span.map(y), false, plan, at))
            if (said) {
              const above = y(span[1]) + (span[1] < 0 ? 15 : -6)
              const text = { x: x(at), y: above, 'text-anchor': 'middle' }
              picture.append(svg('text', text, this.say(span[1], true)))
            }
          })
        )
      } else {
        spans.forEach((points, of) => this.line(picture, points, of, { x, y, area: type === 'area', stacked }))
        const last = spans[0].findLastIndex((span) => span)
        if (series.length === 1 && last > 0) {
          const text = { x: x(last), y: y(spans[0][last][1]) - 10, 'text-anchor': last === count - 1 ? 'end' : 'middle' }
          picture.append(svg('text', text, this.say(spans[0][last][1], true)))
        }
      }

      return {
        nearest: (px) => (bars ? Math.floor((px - left) / band) : Math.round((px - left) / band)),
        show: (at) => {
          mark.replaceChildren(
            bars
              ? svg('rect', { x: x(at) - band / 2, y: top, width: band, height: bottom - top, class: 'at' })
              : svg('line', { x1: x(at), x2: x(at), y1: top, y2: bottom, class: 'at-line' })
          )
          return [x(at), top]
        },
        hide: () => mark.replaceChildren()
      }
    }

    /** One line, or area, of `points`, broken where a value is missing. */
    line(picture, points, of, { x, y, area, stacked }) {
      const runs = [[]]
      points.forEach((span, at) => (span ? runs.at(-1).push([x(at), y(span[1]), y(span[0])]) : runs.push([])))
      for (const run of runs.filter((run) => run.length > 0)) {
        const over = run.map(([px, py]) => `${px} ${py}`).join('L')
        if (area) {
          const under = run.map(([px, , base]) => `${px} ${base}`).reverse().join('L')
          picture.append(
            svg('path', { d: `M${over}L${under}Z`, 'fill-opacity': stacked ? 0.55 : 0.14, style: `fill:${color(of)}` })
          )
        }
        picture.append(
          svg('path', {
            d: `M${over}`,
            fill: 'none',
            'stroke-width': 2,
            'stroke-linejoin': 'round',
            'stroke-linecap': 'round',
            style: `stroke:${color(of)}`
          })
        )
      }
      const last = points.findLastIndex((span) => span)
      if (last >= 0) {
        picture.append(svg('circle', { cx: x(last), cy: y(points[last][1]), r: 4, style: `fill:${color(of)}` }))
      }
    }

    /** The bar of series `of` at point `at`. One stacked on another leaves a gap under it, and only the outermost is round. */
    bar(of, across, thick, [base, end], sideways, { spans, stacked }, at) {
      const [from, to] = spans[of][at]
      const outermost = !stacked || !spans.some((points) => points[at][0] === to && points[at][1] !== to)
      const gap = stacked && from !== 0 && Math.abs(end - base) > GAP ? Math.sign(end - base) * GAP : 0
      return svg('path', { d: bar(across, thick, base + gap, end, sideways, outermost), style: `fill:${color(of)}` })
    }

    /** Draws bars lying down, each with its value, for names too long to stand under upright ones. */
    rows(picture, plan) {
      const { wide, labels, series, spans, stacked } = plan
      const longest = Math.max(...labels.map(width))
      const beside = longest <= wide * 0.35
      const side = stacked ? 1 : series.length
      const thick = side > 2 ? 12 : 16
      const head = beside ? 0 : 20
      const block = side * thick + (side - 1) * GAP
      const row = head + block + 14
      const tall = labels.length * row
      // What stands at the end of a row of stacked bars is their sum.
      const said = stacked
        ? [labels.map((_, at) => series.reduce((sum, { values }) => sum + (values[at] ?? 0), 0))]
        : series.map(({ values }) => values)
      const room = Math.max(...said.flat().map((value) => width(this.say(value)))) + 8
      const ends = [0, ...spans.flat().flatMap((span) => (span ? [span[1]] : []))]
      const [low, high] = [Math.min(...ends), Math.max(...ends)]
      const left = (beside ? longest + 12 : 0) + (low < 0 ? room : 0)
      const right = wide - (high > 0 ? room : 0)
      const x = (value) => left + ((value - low) / (high - low || 1)) * (right - left)
      picture.setAttribute('viewBox', `0 0 ${wide} ${tall}`)
      picture.setAttribute('height', tall)
      const mark = svg('g')
      picture.append(mark)

      labels.forEach((label, at) => {
        const top = at * row + 7
        picture.append(svg('text', { x: 0, y: beside ? top + block / 2 + 4 : top + 12, class: 'soft' }, label))
        spans.forEach((points, of) => {
          const span = points[at]
          if (!span || span[0] === span[1]) return
          const from = top + head + (stacked ? 0 : of * (thick + GAP))
          picture.append(this.bar(of, from, thick, span.map(x), true, plan, at))
        })
        said.forEach((values, of) => {
          const value = values[at]
          if (value === null) return
          const tip = stacked ? Math.max(0, ...spans.map((points) => points[at][1])) : value
          const text = { x: x(tip) + (tip < 0 ? -6 : 6), 'text-anchor': tip < 0 ? 'end' : 'start' }
          text.y = top + head + of * (thick + GAP) + thick / 2 + 4
          picture.append(svg('text', text, this.say(value)))
        })
      })
      return {
        over: true,
        nearest: (_, py) => Math.floor(py / row),
        show: (at) => {
          mark.replaceChildren(svg('rect', { x: 0, y: at * row, width: wide, height: row, rx: 4, class: 'at' }))
          return [wide / 2, at * row]
        },
        hide: () => mark.replaceChildren()
      }
    }

    /** What a point holds, beside it, under the pointer or by the arrow keys. */
    follow(picture, { wide, labels, series }, spot) {
      const tip = html('div', 'tip')
      tip.hidden = true
      let current = -1
      const show = (at) => {
        current = Math.min(Math.max(at, 0), labels.length - 1)
        const [x, y] = spot.show(current)
        const lines = series.map(({ name, values }, of) => {
          const value = html('b', '', this.say(values[current]))
          return series.length > 1 ? html('div', '', swatch(of), name, value) : html('div', '', value)
        })
        if (series.length === 1) lines[0].firstChild.style.cssText = 'margin:0;padding:0'
        tip.replaceChildren(html('span', '', labels[current]), ...lines)
        tip.hidden = false
        const { offsetWidth, offsetHeight } = tip
        const right = x + 12 + offsetWidth <= wide
        const px = Math.max(0, right ? x + 12 : x - 12 - offsetWidth)
        // Lying rows cover the width, so there it stands over the row it tells of.
        const from = picture.getBoundingClientRect().top - this.getBoundingClientRect().top
        const py = from + y - (spot.over ? offsetHeight + 2 : 0)
        tip.style.transform = `translate(${px}px, ${py}px)`
      }
      const hide = () => {
        current = -1
        tip.hidden = true
        spot.hide()
      }
      const point = (event) => {
        const box = picture.getBoundingClientRect()
        show(spot.nearest(event.clientX - box.left, event.clientY - box.top))
      }
      picture.addEventListener('pointermove', point)
      picture.addEventListener('pointerdown', point)
      picture.addEventListener('pointerleave', (event) => event.pointerType === 'mouse' && hide())
      picture.addEventListener('blur', hide)
      picture.addEventListener('keydown', (event) => {
        const by = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 }[event.key]
        if (event.key === 'Escape') hide()
        if (!by) return
        event.preventDefault()
        show(current < 0 && by < 0 ? labels.length - 1 : current + by)
      })
      return tip
    }

    /** The numbers as a table, for a screen reader. */
    table({ labels, series }) {
      const row = (cell, first, rest) => html('tr', '', html('th', '', first), ...rest.map((text) => html(cell, '', text)))
      const names = row('th', '', series.map(({ name }) => name))
      const points = labels.map((label, at) => row('td', label, series.map(({ values }) => this.say(values[at]))))
      return html('div', 'numbers', html('table', '', names, ...points))
    }
  }

  customElements.define('floti-chart', Chart)
})()
