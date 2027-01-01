import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'

// https://v2.tauri.app/start/frontend/vite/
export default defineConfig(async () => ({
  plugins: [react(), tailwindcss()],

  // Evita que o Vite "roube" a porta que o Tauri espera e deixa claro o
  // host/porta fixos usados pelo `devUrl` do tauri.conf.json.
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    host: process.env.TAURI_DEV_HOST || false,
    watch: {
      // Ignora o diretório do backend Rust para não disparar reload do Vite
      // a cada `cargo build`.
      // Também ignora docs/ e .obsidian/: o Obsidian grava o workspace o tempo
      // todo e cada gravação recarregava a janela do app.
      ignored: ['**/src-tauri/**', '**/.obsidian/**', '**/docs/**']
    }
  },
  envPrefix: ['VITE_', 'TAURI_']
}))
