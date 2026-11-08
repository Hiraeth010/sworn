import type { NextConfig } from "next";

const nextConfig: NextConfig = {
  cacheComponents: true,
  partialPrefetching: true,
  transpilePackages: ["@coral-xyz/anchor"],
  // The Llama 4 tokenizer is read from disk by /api/tokenize and by pages that show the exact
  // prompt text.
  outputFileTracingIncludes: {
    "/*": ["./data/**/*"],
    "/api/*": ["./data/**/*"],
  },
  // Vaults were removed (agents only now): send old links to the agents.
  async redirects() {
    return ["/vault", "/vaults", "/vaults/:path*", "/create"].map((source) => ({ source, destination: "/agents", permanent: false }));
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
