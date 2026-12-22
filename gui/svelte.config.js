// Tauri doesn't have a Node.js server to do proper SSR
// so we use adapter-static with a fallback to index.html to put the site in SPA mode
// See: https://svelte.dev/docs/kit/single-page-apps
// See: https://v2.tauri.app/start/frontend/sveltekit/ for more info
import adapter from "@sveltejs/adapter-static";

/** @type {import('@sveltejs/kit').Config} */
const config = {
  // Keep hot-reloaded styles with their component in the dev WebView.
  vitePlugin: { emitCss: process.env.NODE_ENV !== "development" },
  kit: {
    adapter: adapter({
      fallback: "index.html",
    }),
  },
};

export default config;
