import { resolve } from 'node:path'
import { defineConfig } from 'electron-vite'
import react from '@vitejs/plugin-react'

export default defineConfig({
  main: {
    build: {
      // The source isn't published: what is handed out isn't readable either.
      minify: true,
      rollupOptions: {
        // The Rust engine is a native module; it is loaded at runtime, never bundled.
        external: [/engine\/node/]
      }
    }
  },
  preload: { build: { minify: true } },
  renderer: {
    // Minified: otherwise comments in it name the folders it was built in.
    build: { minify: true },
    resolve: {
      alias: { '@': resolve('src/renderer/src') }
    },
    plugins: [react()]
  }
})
