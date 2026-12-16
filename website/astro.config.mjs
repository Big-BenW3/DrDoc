import starlight from "@astrojs/starlight";
import { defineConfig } from "astro/config";

export default defineConfig({
  // Placeholder origin for canonical URLs and the sitemap. Replace with the
  // real domain when the site is deployed.
  site: "https://drdoc.example",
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
