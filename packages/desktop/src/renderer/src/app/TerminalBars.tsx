import type { JSX } from 'react'
import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react'
import { FindBar } from '@floti/ui'
import type { TerminalHost } from '../terminal'

const nothing = (): (() => void) => () => undefined

/**
 * What a terminal's tab lays over its terminal, in the corner: that it has
 * another device's size, with the way to take it back, and the find bar.
 *
 * Laid over rather than above it: a bar that took room would change the size
 * that fits the pane, which is the size being asked for.
 */
export function TerminalBars({ host }: { host: TerminalHost | null }): JSX.Element | null {
  const elsewhere = useSyncExternalStore(host?.onElsewhere ?? nothing, () => host?.elsewhere() ?? false)
  const asked = useSyncExternalStore(host?.find.subscribe ?? nothing, () => host?.find.asked() ?? 0)
  if (host === null) return null
  return (
    <>
      {elsewhere && (
        <div
          role="status"
          data-terminal-elsewhere
          className="absolute bottom-2 right-3 z-[3] flex items-center gap-2 rounded-well border border-border-strong bg-surface-raised py-1 pl-2.5 pr-1 text-[11px] text-fg-muted"
        >
          Sized for another device
          <button
            type="button"
            onClick={() => {
              host.takeSize()
              host.term.focus()
            }}
            className="rounded px-1.5 py-0.5 text-fg transition-colors hover:bg-hover"
          >
            Fit here
          </button>
        </div>
      )}
      {asked > 0 && <TerminalFindBar host={host} asked={asked} />}
    </>
  )
}

function TerminalFindBar({ host, asked }: { host: TerminalHost; asked: number }): JSX.Element {
  const { find } = host
  const inputRef = useRef<HTMLInputElement>(null)
  const [query, setQuery] = useState('')
  const results = useSyncExternalStore(find.subscribe, find.results)
  // Asked for again, it takes the keyboard back with what is in it selected.
  useEffect(() => {
    inputRef.current?.focus()
    inputRef.current?.select()
  }, [asked])
  const close = useCallback(() => {
    find.close()
    host.term.focus()
  }, [find, host])
  return (
    <FindBar
      mode="find"
      query={query}
      at={results.at}
      count={results.count}
      enter={-1}
      inputRef={inputRef}
      onQueryChange={(text) => {
        setQuery(text)
        find.search(text)
      }}
      onStep={(delta) => find.step(query, delta < 0 ? -1 : 1)}
      onClose={close}
    />
  )
}
