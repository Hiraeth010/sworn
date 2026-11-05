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
        loaders: ["@tailwindcss/turbopack"],
        as: "*.css",
      },
    },
  },
};

export default nextConfig;
