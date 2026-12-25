import tailwindcss from "@tailwindcss/vite";
import { appendFileSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { type Plugin, defineConfig } from "vite";
import solid from "vite-plugin-solid";

const root = fileURLToPath(new URL("..", import.meta.url));

const LICENSES = "licenses.txt";

/** Adds the licenses of what only the styles import, which `build.license` does not see. */
function styleLicenses(names: string[]): Plugin {
  const text = (path: string) => readFileSync(new URL(`node_modules/${path}`, import.meta.url));
  return {
    name: "style-licenses",
    apply: "build",
    writeBundle({ dir }) {
      const licenses = names.map((name) => `\n## ${name}\n\n${text(`${name}/LICENSE`)}`);
      appendFileSync(`${dir}/${LICENSES}`, licenses.join(""));
    },
  };
}

export default defineConfig({
  plugins: [
    solid(),
    tailwindcss(),
    styleLicenses(["@fontsource-variable/geist", "@fontsource-variable/geist-mono", "tailwindcss"]),
  ],
  // Relative, so that the result works in any folder of a website.
  base: "./",
  resolve: {
    // The package as built from this checkout, by scripts/npm-package.sh.
    alias: { "@hypertext-instruments/hark": `${root}crates/hark-wasm/pkg/hark.js` },
  },
  server: { fs: { allow: [root] } },
  build: {
    target: "es2023",
    // As files, since the content security policy has no `data:` for fonts.
    assetsInlineLimit: 0,
    // The licenses of the dependencies ask to be passed on with them.
    license: { fileName: LICENSES },
  },
});
