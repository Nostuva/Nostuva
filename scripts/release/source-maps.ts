import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import type { Plugin } from "vite";

const COPIED_MAP_REFERENCE = /\n?\/[/*][#@]\s*sourceMappingURL\s*=[^\n]*\s*$/;

export function privateSourceMaps(): Plugin {
  return {
    name: "nostuva-private-source-maps",
    apply: "build",
    enforce: "post",
    generateBundle(options, bundle) {
      const output = resolve(process.env.NOSTUVA_SYMBOLS_DIR ?? "node_modules/.cache/nostuva-symbols", "frontend");
      for (const [name, asset] of Object.entries(bundle)) {
        if (asset.type === "asset" && /\.(?:[cm]?js|css)$/.test(name)) {
          // A copied asset such as the pdf.js worker names a map that is not shipped.
          const text = typeof asset.source === "string" ? asset.source : new TextDecoder().decode(asset.source);
          if (COPIED_MAP_REFERENCE.test(text)) asset.source = text.replace(COPIED_MAP_REFERENCE, "\n");
        }
        if (asset.type !== "asset" || !name.endsWith(".map")) continue;
        const destination = join(output, options.dir?.includes("server") ? "server" : "client", name);
        mkdirSync(dirname(destination), { recursive: true, mode: 0o700 });
        writeFileSync(destination, asset.source, { mode: 0o600 });
        delete bundle[name];
      }
    },
  };
}
