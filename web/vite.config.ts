import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL(".", import.meta.url)).replace(/\/$/, "");

export default defineConfig({
  base: "/x265/",
  plugins: [react()],
  resolve: {
    dedupe: ["react", "react-dom"],
    alias: {
      react: `${root}/node_modules/react`,
      "react-dom": `${root}/node_modules/react-dom`,
      "react/jsx-runtime": `${root}/node_modules/react/jsx-runtime.js`,
      "react/jsx-dev-runtime": `${root}/node_modules/react/jsx-dev-runtime.js`,
    },
  },
  build: {
    outDir: "dist",
    emptyOutDir: true,
    assetsDir: "_astro",
  },
});
