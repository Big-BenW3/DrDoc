import starlight from "@astrojs/starlight";
import { defineConfig } from "astro/config";

export default defineConfig({
  // Canonical origin for URLs and the sitemap. The custom domain replaces
  // this GitHub Pages URL once one is registered.
  site: "https://big-benw3.github.io/DrDoc",
  base: process.env.ASTRO_BASE ?? "/",
  integrations: [
    starlight({
      title: "DrDoc Docs",
      description: "Your private offline PDF and document studio. Documentation for the desktop app and the drdoc CLI.",
      customCss: ["./src/styles/starlight.css"],
      sidebar: [
        {
          label: "Start",
          items: [
            { label: "Getting started", slug: "getting-started" },
            { label: "User guide", slug: "user-guide" },
          ],
        },
        {
          label: "Reference",
          items: [
            { label: "CLI reference", slug: "cli-reference" },
            { label: "Privacy", slug: "privacy" },
          ],
        },
        {
          label: "Project",
          items: [
            { label: "Contributing", slug: "contributing" },
            { label: "Troubleshooting", slug: "troubleshooting" },
          ],
        },
      ],
    }),
  ],
});
