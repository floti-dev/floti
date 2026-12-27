import { defineConfig } from 'vitest/config'

// The runtime's rules, the scripts' and the plugins', which reach no phone, no core and no real clock.
export default defineConfig({
  // packages/core/src/chat imports it, and this workspace installs it for itself.
  resolve: { dedupe: ['marked'] },
  test: { include: ['src/**/*.test.ts', 'scripts/**/*.test.mjs', 'plugins/**/*.test.mjs'] }
})
