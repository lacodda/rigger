import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'
import { fileURLToPath } from 'node:url'
import { version } from './version.ts'

// Tauri takes the page from a port of its own and a build from dist/.
export default defineConfig({
  plugins: [
    react(),
    tailwindcss(),
    // The splash in index.html prints the version before the bundle has
    // loaded, so the number is written into the page as it is built.
    {
      name: 'rigger:splash-version',
      transformIndexHtml: (html) => html.replace('__APP_VERSION__', version),
    },
  ],
  define: { __APP_VERSION__: JSON.stringify(version) },
  resolve: {
    alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) },
  },
  clearScreen: false,
  server: {
    port: 1421,
    strictPort: true,
    watch: { ignored: ['**/src-tauri/**'] },
  },
})
