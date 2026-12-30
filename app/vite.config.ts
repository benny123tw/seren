import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vite'

export default defineConfig({
  plugins: [vue()],
  clearScreen: false,
  server: {
    host: '127.0.0.1',
    port: 1430,
    strictPort: true,
    watch: { ignored: ['**/src-tauri/**'] },
    // The parent folder has a pnpm-workspace.yaml; without this the whole repository is served
    fs: { allow: ['.'] },
  },
  build: { target: 'esnext' },
})
