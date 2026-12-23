import { cloudflare } from '@cloudflare/vite-plugin'
import { defineConfig } from 'vite'

// How cf bundles the Worker. The tests have vitest.config.ts instead.
export default defineConfig({ plugins: [cloudflare()] })
