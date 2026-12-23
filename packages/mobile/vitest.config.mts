import { defineConfig } from 'vitest/config'

// The runtime's rules and the scripts', which reach no phone, no core and no real clock.
export default defineConfig({ test: { include: ['src/**/*.test.ts', 'scripts/**/*.test.mjs'] } })
