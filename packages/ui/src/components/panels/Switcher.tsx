import { useEffect, useId, useMemo, useRef, useState, type CSSProperties, type JSX, type KeyboardEvent } from 'react'
import type { PaneRect } from '@floti/core/types'
import { cn } from '../../lib/cn'
import { ROW_SELECTED } from '../../lib/rows'
import { SearchIcon } from '../icons'
import { NeedsYou, needsYouWords } from '../NeedsYou'
import { Overlay } from '../Overlay'
import { StateMark } from '../StateMark'
import { GroupIcon } from './GroupIcon'
import { PanelIconView } from './PanelIconView'
import type { PanelIcon, PanelState } from './types'

/** One panel of a tile's plan. */
export interface SwitcherPanel {
  id: string
  /** Where it stands, as fractions of the whole. */
  rect: PaneRect
  name: string
  /** Null for what the window does not know. */
  icon: PanelIcon | null
  /** Its state, drawn in place of its icon. Undefined for what has none. */
  state?: PanelState | undefined
}

/** A group, or a session that is in none. */
export interface SwitcherTile {
  key: string
  name: string
  /** Undefined for a group with no session. */
  state: PanelState | undefined
  /** How many of its sessions need the user: of a session by itself, 1. */
  needing: number
  isGroup: boolean
  /** It is what is on show. */
  isHere: boolean
  /** How long ago it was used, or null where that is not known. */
  age: string | null
  /** What is in it, or where it runs. */
  facts: readonly string[]
  panels: readonly SwitcherPanel[]
  /** The panel that was found, which it is opened at. */
  found: { id: string; name: string } | null
}

export interface SwitcherProps<Tile extends SwitcherTile = SwitcherTile> {
  /** What there is for what is typed, in order. */
  find: (typed: string) => readonly Tile[]
  /** The tile that is chosen until another is. */
  first: (tiles: readonly Tile[]) => string | null
  onGo: (tile: Tile) => void
  onDismiss: () => void
}

const LABEL = 'Find group or session'
/** The space between a plan's panels, in pixels. */
const GAP = 4

const share = (fraction: number): string => `(100% + ${String(GAP)}px) * ${String(fraction)}`
const placed = ({ x, y, width, height }: PaneRect): CSSProperties => ({
  left: `calc(${share(x)})`,
  top: `calc(${share(y)})`,
  width: `calc(${share(width)} - ${String(GAP)}px)`,
  height: `calc(${share(height)} - ${String(GAP)}px)`
})

/** Where an arrow goes from tile `at` of `count`, `columns` to a row: along the rows, and round at the ends. */
export function tileToward(key: string, at: number, count: number, columns: number): number | null {
  if (count === 0) return null
  switch (key) {
    case 'ArrowRight':
      return (at + 1) % count
    case 'ArrowLeft':
      return (at - 1 + count) % count
    case 'ArrowDown': {
      const isLastRow = Math.floor(at / columns) === Math.floor((count - 1) / columns)
      return isLastRow ? at % columns : Math.min(at + columns, count - 1)
    }
    case 'ArrowUp':
      return at >= columns ? at - columns : Math.min(Math.floor((count - 1) / columns) * columns + at, count - 1)
    default:
      return null
  }
}

/** Goes to a group or a session: typed for by name, or found by how its panels stand. */
export function Switcher<Tile extends SwitcherTile>({ find, first, onGo, onDismiss }: SwitcherProps<Tile>): JSX.Element {
  const ids = useId()
  const gridRef = useRef<HTMLDivElement>(null)
  const [typed, setTyped] = useState('')
  /** The tile the arrows or the pointer went to, by its key. Null until one did. */
  const [chosen, setChosen] = useState<string | null>(null)
  const tiles = useMemo(() => find(typed), [find, typed])
  const found = tiles.findIndex(({ key }) => key === chosen)
  const start = found >= 0 ? null : first(tiles)
  const at = found >= 0 ? found : Math.max(0, tiles.findIndex(({ key }) => key === start))
  const current = tiles[at]
  const currentKey = current?.key

  useEffect(() => {
    gridRef.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' })
  }, [currentKey])

  /** How many tiles are in a row, as they are drawn. */
  const columns = (): number => {
    const drawn = [...(gridRef.current?.querySelectorAll<HTMLElement>('[data-switcher-tile]') ?? [])]
    return Math.max(1, drawn.filter(({ offsetTop }) => offsetTop === drawn[0]?.offsetTop).length)
  }
  const onKeyDown = (event: KeyboardEvent): void => {
    if (event.nativeEvent.isComposing) return
    if (event.key === 'Enter') {
      event.preventDefault()
      if (current !== undefined && !event.repeat) onGo(current)
      return
    }
    if (!event.key.startsWith('Arrow') || event.shiftKey || event.altKey || event.metaKey) return
    event.preventDefault()
    const next = tileToward(event.key, at, tiles.length, columns())
    if (next !== null) setChosen(tiles[next]?.key ?? null)
  }

  return (
    <Overlay aria-label={LABEL} data-switcher align="top" className="max-w-[980px]" onDismiss={onDismiss} onKeyDown={onKeyDown}>
      <header className="flex h-[50px] shrink-0 items-center gap-2.5 border-b border-border px-4">
        <SearchIcon width={15} height={15} className="shrink-0 text-fg-muted" />
        <input
          autoFocus
          value={typed}
          onChange={(event) => {
            setTyped(event.target.value)
            setChosen(null)
          }}
          role="combobox"
          aria-label={LABEL}
          aria-expanded="true"
          aria-controls={`${ids}-tiles`}
          aria-activedescendant={current === undefined ? undefined : `${ids}-${String(at)}`}
          aria-autocomplete="list"
          spellCheck={false}
          placeholder={LABEL}
          className="min-w-0 flex-1 field-bare text-title font-normal focus:outline-none"
        />
      </header>
      <div
        ref={gridRef}
        id={`${ids}-tiles`}
        role="listbox"
        aria-label="Groups and sessions"
        tabIndex={-1}
        className="relative grid max-h-[640px] min-h-0 scroll-p-2 grid-cols-[repeat(auto-fill,minmax(230px,1fr))] gap-1 overflow-y-auto p-2 outline-none"
      >
        {tiles.map((tile, index) => (
          <TileOption
            key={tile.key}
            id={`${ids}-${String(index)}`}
            tile={tile}
            isChosen={index === at}
            onChoose={() => setChosen(tile.key)}
            onGo={() => onGo(tile)}
          />
        ))}
        {tiles.length === 0 && <p className="col-span-full px-2 py-1.5 text-secondary text-fg-muted">No results</p>}
      </div>
    </Overlay>
  )
}

interface TileProps {
  id: string
  tile: SwitcherTile
  isChosen: boolean
  onChoose: () => void
  onGo: () => void
}

function TileOption({ id, tile, isChosen, onChoose, onGo }: TileProps): JSX.Element {
  const { name, state, needing, isGroup, isHere, age, facts, panels, found } = tile
  const isFoundInPlan = found !== null && panels.some((panel) => panel.id === found.id)
  const when = isHere ? 'Here' : age
  const needs = needing === 0 ? null : needsYouWords(isGroup ? needing : undefined)
  return (
    <div
      id={id}
      data-switcher-tile={tile.key}
      role="option"
      aria-selected={isChosen}
      aria-label={[name, found?.name, needs, ...facts, when].filter((part) => part != null).join(', ')}
      onMouseDown={(event) => event.preventDefault()}
      onMouseMove={isChosen ? undefined : onChoose}
      onClick={onGo}
      className={cn('min-w-0 cursor-default rounded-field px-[9px] pt-[9px] pb-2.5 transition-colors', isChosen && ROW_SELECTED)}
    >
      <div className="relative mb-[11px] h-[136px]">
        {panels.length === 0 && <div className="h-full rounded-small bg-fill-faint" />}
        {panels.map((panel) => (
          <PlanPanel key={panel.id} panel={panel} isFound={panel.id === found?.id} />
        ))}
      </div>
      <div className="flex h-5 items-center gap-[7px]">
        {state === undefined ? (
          <span className="text-fg-muted">
            <GroupIcon layout={panels.map(({ rect }) => rect)} size={12} />
          </span>
        ) : (
          <StateMark state={state} />
        )}
        <span className="min-w-0 flex-1 truncate text-strong text-fg">{name}</span>
        {when !== null && <span className={cn('shrink-0 text-meta tabular-nums', isChosen ? 'text-fg-muted' : 'text-fg-subtle')}>{when}</span>}
      </div>
      <div className="flex h-[18px] gap-3 overflow-hidden pl-[19px] text-secondary whitespace-nowrap text-fg-muted">
        {found !== null && !isFoundInPlan && <span className="truncate text-accent-text">{found.name}</span>}
        {needing > 0 && <NeedsYou mark={false} count={isGroup ? needing : undefined} />}
        {facts.map((fact, index) => (
          <span key={index} className="truncate">
            {fact}
          </span>
        ))}
      </div>
    </div>
  )
}

function PlanPanel({ panel, isFound }: { panel: SwitcherPanel; isFound: boolean }): JSX.Element {
  const { rect, name, icon, state } = panel
  return (
    <div
      data-plan-panel={panel.id}
      data-found={isFound || undefined}
      style={placed(rect)}
      className={cn(
        'absolute flex items-start gap-[5px] overflow-hidden rounded-small p-[7px] text-[11px] leading-[13px]',
        isFound ? 'bg-chosen-hover text-accent-text' : cn('text-fg-muted', icon?.kind === 'terminal' ? 'bg-surface-sunken' : 'bg-fill')
      )}
    >
      {state !== undefined ? (
        <StateMark state={state} size={10} className="mt-px" />
      ) : (
        icon !== null && (
          <span className="shrink-0">
            <PanelIconView icon={icon} size={12} />
          </span>
        )
      )}
      <span className="min-w-0 truncate">{name}</span>
    </div>
  )
}
