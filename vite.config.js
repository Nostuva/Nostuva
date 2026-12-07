import { defineConfig } from "vite";
import { sveltekit } from "@sveltejs/kit/vite";
import adapter from "@sveltejs/adapter-static";
import { vitePreprocess } from "@sveltejs/vite-plugin-svelte";
import tailwindcss from "@tailwindcss/vite";
import { keepSceneAssetsAsFiles } from "./scripts/release/scene-assets.ts";
import { privateSourceMaps } from "./scripts/release/source-maps.ts";
import { spawnSync } from "node:child_process";
import { isAbsolute } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const host = process.env.TAURI_DEV_HOST;
// An optional Vite plugin kept outside the repository (for example an automation bridge),
// named by absolute path; its default export is a plugin or a function returning one.
// Without it, dev and build run unchanged.
const devPluginPath = process.env.NOSTUVA_DEV_PLUGIN;
const devPlugins = [];
if (devPluginPath) {
  if (!isAbsolute(devPluginPath))
    throw new Error("NOSTUVA_DEV_PLUGIN must be an absolute path");
  const plugin = (await import(pathToFileURL(devPluginPath).href)).default;
  devPlugins.push(typeof plugin === "function" ? plugin() : plugin);
}
// A short label shown beside the version (About, settings status line); empty by default.
const buildLabel = process.env.NOSTUVA_BUILD_LABEL ?? "";
if (buildLabel.length > 300) throw new Error("NOSTUVA_BUILD_LABEL is longer than 300 characters");
const commit = spawnSync("git", ["rev-parse", "--short=12", "HEAD"], {
  cwd: new URL(".", import.meta.url),
  encoding: "utf8",
  stdio: ["ignore", "pipe", "ignore"],
}).stdout?.trim();

export default defineConfig({
  define: {
    __NOSTUVA_BUILD_LABEL__: JSON.stringify(buildLabel),
    __NOSTUVA_COMMIT__: JSON.stringify(
      commit && /^[a-f0-9]{12}$/.test(commit) ? commit : "unknown",
    ),
  },
  plugins: [
    ...devPlugins,
    privateSourceMaps(),
    tailwindcss(),
    sveltekit({
      preprocess: vitePreprocess(),
      adapter: adapter({ fallback: "index.html" }),
      alias: {
        $lib: "./src/lib",
        $icons: "./src/lib/assets/icons",
        $components: "./src/lib/components",
        $animations: "./src/lib/components/Animations",
        $types: "./src/lib/types",
        $runes: "./src/lib/runes",
        $commands: "./src/lib/commands",
      },
      version: { pollInterval: 0 },
    }),
  ],
  resolve: {
    alias: [
      {
        find: /^@tauri-apps\/api\/core$/,
        replacement: fileURLToPath(
          new URL("./src/lib/ipc/tauriCore.ts", import.meta.url),
        ),
      },
    ],
  },
  build: { sourcemap: "hidden", assetsInlineLimit: keepSceneAssetsAsFiles },
  clearScreen: false,
  server: {
    port: Number(process.env.NOKOZU_DEV_PORT ?? 1420),
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
    watch: { ignored: ["**/src-tauri/**"] },
  },
});
