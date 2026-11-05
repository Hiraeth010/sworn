import type { NextConfig } from "next";

const nextConfig: NextConfig = {
  cacheComponents: true,
  partialPrefetching: true,
  transpilePackages: ["@coral-xyz/anchor"],
  // The Llama 4 tokenizer + digit table are read from disk by the template builder and by pages
  // that show the exact prompt text.
  outputFileTracingIncludes: {
    "/*": ["./data/**/*"],
    "/vaults/*": ["./data/**/*"],
    "/api/*": ["./data/**/*"],
  },
  turbopack: {
    rules: {
      "*.css": {
        // Preserve native CSS Module class exports; only global CSS needs Tailwind.
        condition: { not: { path: "**/*.module.css" } },
        loaders: ["@tailwindcss/turbopack"],
        as: "*.css",
      },
    },
  },
};

export default nextConfig;
