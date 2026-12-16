/**
 * Speed budgets for the history store. A `*.speed.test.ts` file never runs in
 * `pnpm test`, `pnpm check` or CI: a shared runner's timing is not the code's,
 * and a budget that fails there stops a release for nothing. `pnpm test:speed`
 * runs it, locally, on request, at the end of an effort (docs/TESTING.md).
 */
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { openStore, type Store } from './db'
import { historySummary, indexHistory, readHistorySessions } from './history'

const HISTORY = 'C:\\Users\\x\\.claude\\history.jsonl'

// Recorded directories as the CLI writes them on this OS.
const ALPHA = process.platform === 'win32' ? 'C:\\repos\\alpha' : '/repos/alpha'
const BETA = process.platform === 'win32' ? 'C:\\repos\\beta' : '/repos/beta'

let store: Store

beforeEach(() => {
  store = openStore({ file: ':memory:' })
})

afterEach(() => {
  store.close()
})

interface Prompt {
  sessionId: string
  text: string
  project: string
}

/** Indexes the prompts as one pass over the history file, a second apart. */
function index(prompts: Prompt[]): void {
  let clock = 1_700_000_000_000
  indexHistory(store, {
    file: HISTORY,
    tail: {
      lines: prompts.map((p) => ({
        sessionId: p.sessionId,
        project: p.project,
        timestamp: (clock += 1000),
        display: p.text
      })),
      bytes: 100,
      reset: false,
      skipped: 0
    },
    transcripts: new Map(),
    directoryExists: () => true
  })
}

describe('search speed', () => {
  /**
   * The bound a keystroke has to beat. The query measures around a millisecond
   * over this machine's 3,470 prompts, so a hundred is two orders of magnitude
   * of room: what this catches is a search that stopped using the index or
   * started doing a query per row, not a slow afternoon.
   */
  it('answers a search over 3,200 prompts within 100ms at the 95th percentile', () => {
    const subjects = ['geofencing', 'the parser', 'release notes', 'a flaky test', 'the schema']
    index(
      Array.from({ length: 3200 }, (_, i) => ({
        sessionId: `s${String(i % 800)}`,
        text: `prompt ${String(i)} about ${subjects[i % subjects.length] ?? ''}`,
        project: i % 2 === 0 ? ALPHA : BETA
      }))
    )
    expect(historySummary(store, HISTORY)).toMatchObject({ sessions: 800, prompts: 3200 })

    const timings: number[] = []
    for (const term of ['geofenc', 'parser', 'prompt 31', 'nothing matches this', 'beta']) {
      for (let run = 0; run < 8; run++) {
        const started = performance.now()
        readHistorySessions(store, { search: term })
        timings.push(performance.now() - started)
      }
    }
    timings.sort((a, b) => a - b)
    expect(timings[Math.ceil(timings.length * 0.95) - 1]).toBeLessThan(100)
  })
})
