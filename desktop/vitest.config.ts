import { fileURLToPath } from 'node:url'
import { defineConfig } from 'vitest/config'
import { version } from './version.ts'

// Dates on screen are drawn in local time, and the tests should not read
// "07:00" on one machine and "10:00" on another. Set before any worker starts.
process.env.TZ = 'UTC'

export default defineConfig({
  resolve: {
    alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) },
  },
  define: { __APP_VERSION__: JSON.stringify(version) },
  test: {
    environment: 'jsdom',
    include: ['src/**/*.test.{ts,tsx}'],
    setupFiles: ['src/test/setup.ts'],
    // Each file mounts the whole window; more of them at once starve each
    // other on a laptop.
    maxWorkers: 4,
    testTimeout: 15_000,
  },
})
