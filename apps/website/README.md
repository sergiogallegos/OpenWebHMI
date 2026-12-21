# `@openwebhmi/website` — marketing + docs site

The public-facing OpenWebHMI website. Built with [Astro 7](https://astro.build/) as static HTML; no SSR. The standalone /play/ route embeds the browser simulator built by runtime-web. The output deploys to any static host (GitHub Pages, Cloudflare Pages, Vercel, Netlify) for free.

## Pages

| Path | Purpose |
|---|---|
| `/` | Landing — hero, why, scope envelope, stack comparison, phase status. |
| `/play/` | Interactive simulation. The ZIP also contains the same offline page, legal files and separate EtherNet/IP and OPC UA assembly kits. |
| `/demo` | Illustrated machine demo, Designer wizard, local driver walkthrough and downloadable PDF. |
| `/docs` | Documentation index. Links to canonical markdown in the repo. A first-class docs site (search, versioned reference) ships in Phase 4. |
| `/download` | "How to build from source" today. Pre-built installers ship in Phase 4. |
| `/about` | Mission, contribution model, AI-collaboration workflow, license, maintainer. |
| `/404` | Standard 404. |

## Dev

```bash
pnpm install
pnpm --filter @openwebhmi/website dev
# → http://localhost:4321
```

Use Python 3.11+ and the workspace Node and pnpm versions. Both dev and build run `pnpm run demo` in the site package. This builds the runtime example and packages it with `scripts/package_cell.py`. Restart dev after changing runtime code. Generated HTML, legal files and ZIP are ignored by Git. Rebuild the tracked brochure separately with ReportLab and `python3 scripts/build_machine_brochure.py` from the repo root.

`astro check` runs as part of `build` so type errors block deploy.

## Navigation, community and sponsorship checks

Before publishing changes to the shared header/footer or community components:

1. Check every route at desktop, tablet and narrow mobile widths in light and
   dark themes. Desktop navigation must be visible independently of the mobile
   disclosure; the mobile menu opens and closes with pointer and keyboard input.
2. Confirm the active route has `aria-current="page"`, focus is visible and the
   page has no horizontal overflow. Menu links remain usable without JavaScript.
3. Verify GitHub is the main feedback action, with smaller X/personal-site links.
   Check official logo images load in both themes and keep their aspect ratios.
4. Check Sponsor links in the header, homepage support card, About page and footer
   point to the configured GitHub Sponsors profile. No sponsor iframe is embedded.
5. Validate bundled social-mark provenance with `scripts/validate-licenses --self-test`
   from the repository root. Assets in `public/brands/` retain their brand-owner terms.

## Build

```bash
pnpm --filter @openwebhmi/website build
# → apps/website/dist/
```

The `dist/` directory is a static site ready to upload anywhere. Per host:

| Host | Notes |
|---|---|
| **Cloudflare Pages (current)** | See [`DEPLOY.md`](DEPLOY.md) for the dashboard walkthrough. Auto-deploys on push to `main`; preview URLs on every PR. |
| GitHub Pages | Push `dist/` to a `gh-pages` branch (or use `peaceiris/actions-gh-pages`). |
| Vercel | Same shape; framework preset = Astro. |

## Brand assets

The favicon and OpenGraph image in `public/` are copies from the project's [`brand/`](../../brand/) directory. If the brand assets change, sync them with:

```bash
cp brand/openwebhmi-favicon-blue.svg apps/website/public/favicon.svg
cp brand/openwebhmi-mark-blue.svg    apps/website/public/og-image.svg
```

(A small build script in Phase 4 will automate this.)

## Why Astro, not Next.js / Docusaurus / VitePress

- **Static-first.** This is a marketing + docs site, not an app. SSG output is faster, cheaper, and more reliable than SSR.
- **No framework lock-in.** Astro can host React / Vue / Svelte islands when something genuinely needs interactivity. We don't yet, but the option is there.
- **MDX-ready.** When we want to render the canonical `docs/` markdown into the website (rather than linking to GitHub), Astro Content Collections handle this cleanly.
- **Boring HTML.** No client-side router, no hydration cost on a static page. Good for Lighthouse, good for SEO, good for low-spec plant-floor browsers.

## Roadmap (this site, not the platform)

- **v0.1** — landing + docs index linking to GitHub markdown. *(this commit)*
- **v0.2** — render `docs/*.md` directly via Astro Content Collections; full-text search via Pagefind.
- **v0.3** — embedded interactive demo (browser runtime hitting a hosted gateway) — Phase 2+ deliverable.
- **v1.0** — versioned API reference (rustdoc + TS reference), tutorial series, blog/changelog at `/blog`.

## Out of scope

- Authentication (Phase 3 platform feature, not a website concern).
- User accounts / dashboards.
- Backend services for the website itself — keep it static.

## Machine demo and brochure

The OpenWebHMI palette is the default in the gallery, browser simulation, runtime and Designer machine preview. Refresh the desktop and phone screenshots together with `palette-openwebhmi-light.png` (1920 × 1080), the social banners and both PDFs. Keep historical hardware evidence separate.

The website build generates `public/OpenWebHMI-demo.zip`. Its `rockwell/` folder includes the [Cell 1 kit](../../examples/projects/cell1/README.md) and [one-prompt setup](../../examples/projects/cell1/AGENTS.md). The `opcua/` folder includes the [read-only kit](../../examples/projects/cell1-opcua/README.md) and [agent setup](../../examples/projects/cell1-opcua/AGENTS.md). Packaging checks both tested ACD digests and uses an explicit file list. Never open the repository ACD in place for editing. Work on a private copy. After building, extract the ZIP and run `node "<extracted folder>/rockwell/start.ts" --check` from a built checkout. Verify the matching gateway and simulator binaries are current. Run `python "<extracted folder>/opcua/prepare.py" <new-private-folder>` and verify 53 loopback mappings. Confirm the ZIP's index.html matches the built play/index.html and has no network access. Distribution review of the controller package remains a separate release step.

The [demo page](src/pages/demo.astro) links fifteen 1440 × 900 captures in `public/screenshots`. Use the [capture guide](../../examples/projects/automated-cell-1/AGENTS.md) after visual changes. With Python and ReportLab installed, run `python3 scripts/build_machine_brochure.py` at the repository root. Review the eight pages and links, then rebuild the site with `pnpm --dir apps/website build`. The downloadable artifact is `public/OpenWebHMI-brochure.pdf`. The matching standalone copy in `output/pdf` can be uploaded as a document after publication. The guide link targets the public /demo/ route.
