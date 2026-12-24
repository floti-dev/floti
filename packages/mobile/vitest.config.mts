import { defineConfig } from 'vitest/config'

// The runtime's rules, the scripts' and the plugins', which reach no phone, no core and no real clock.
export default defineConfig({ test: { include: ['src/**/*.test.ts', 'scripts/**/*.test.mjs', 'plugins/**/*.test.mjs'] } })
