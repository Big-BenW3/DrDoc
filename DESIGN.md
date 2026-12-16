# DrDoc design system (desktop app)

Last updated: 2026-12-16

## Direction

Apple-style minimal: white/gray canvas, vivid orange accent, system blue
as the third colour. Plain-language labels everywhere (Compressor =
"Shrink File Size"). Motion is feedback, not decoration: strong
`cubic-bezier(0.23, 1, 0.32, 1)` ease-out, UI entrances ≤240ms, instant
press feedback (scale 0.97 @100ms), transform/opacity only, gentler
opacity-only motion under `prefers-reduced-motion`.

## Tokens

- Canvas: #F5F5F7, panel #FFFFFF, ink #1D1D1F, secondary #6E6E73
- Accent orange #E85A17 (primary actions); third colour Apple blue
  #0066CC (savings/links); semantic green for success/lock
- Sidebar: #FBFBFD with hairline border; active pill #ECECF0
- Borders: #E5E5EA hairlines; radius 10–14px; soft neutral shadows
- Type: system sans (SF on Apple platforms, Segoe UI on Windows) with
  tight tracking for headings — ships offline, no webfont downloads.
  Georgia serif is reserved for document/page previews only.

## Rules

- One accent; no gradients; no pure black/white.
- Before/after savings are always visual (bars + % + sizes).
- Every control maps to a real drdoc-core operation.
- Progress is cancellable; errors are plain-language banners.
