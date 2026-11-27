import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

// In dev, Vite serves the SPA on :5173 and forwards backend paths to the
// Loco server on :5150, so the session cookie stays same-origin.
const backend = process.env.BACKEND_URL || 'http://localhost:5150'

export default defineConfig({
  plugins: [vue()],
  server: {
    proxy: {
      '/auth': backend,
      '/internal': backend,
      '/api': backend,
      '/_health': backend,
    },
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
  },
})
