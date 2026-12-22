import { defineConfig } from 'vitest/config'

// The runtime's rules, which reach no phone, no core and no real clock.
export default defineConfig({ test: { include: ['src/**/*.test.ts'] } })
