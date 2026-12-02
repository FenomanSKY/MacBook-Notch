import { registerHooks } from "node:module";
import { existsSync } from "node:fs";

registerHooks({ resolve(specifier, context, next) {
  if (specifier.startsWith(".") && context.parentURL?.includes("/src/")) {
    for (const suffix of [".ts", "/index.ts"]) {
      const url = new URL(specifier + suffix, context.parentURL);
      if (existsSync(url)) return next(url.href, context);
    }
  }
  // Vite mengimpor JSON tanpa atribut; Node butuh `type: json`.
  if (specifier.endsWith(".json") && context.parentURL?.includes("/src/")) {
    return { ...next(specifier, context), importAttributes: { type: "json" } };
  }
  return next(specifier, context);
} });
