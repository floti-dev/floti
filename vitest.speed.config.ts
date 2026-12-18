import { defineConfig } from 'vitest/config'
import { TEST_TIMEOUT } from './test/patience'

/**
 * The speed budgets, and nothing else: every `*.speed.test.ts` file, in Node.
 * `pnpm test:speed` runs them, locally, on request, at the end of an effort;
 * `vitest.config.ts` leaves them out, so `pnpm test`, `pnpm check` and CI never
 * do (docs/TESTING.md). Nothing else runs beside them, so their timings are
 * the code's, not a busy run's.
 */
export default defineConfig({
  test: {
    name: 'speed',
    // The same files `vitest.config.ts` leaves out as SPEED.
    include: ['packages/**/*.speed.test.{ts,tsx}'],
    environment: 'node',
    pool: 'forks',
    maxWorkers: 1,
    testTimeout: TEST_TIMEOUT,
    hookTimeout: TEST_TIMEOUT,
    globalSetup: ['test/run-root.ts']
  }
})
