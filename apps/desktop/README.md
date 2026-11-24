# Skillsbase desktop

Tauri 2 + SvelteKit shell over the same Rust engine as the CLI.

```bash
npm install
npm start          # opens the Skillsbase window (tauri dev)
```

**Do not** use a browser tab on `http://127.0.0.1:1420` for real work — Tauri IPC (`invoke`) only exists inside the desktop window. `npm run dev` starts Vite alone for frontend tooling; `npm start` / `npm run tauri dev` is the product path.
