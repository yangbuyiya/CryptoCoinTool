# Trend Workbench

The chart uses the same pinned revision and licenses. `ui/chart-viewport.mjs` adapts
`chart-viewport.ts` to a single series with a live tail and pointer-based zoom.
`ui/chart-levels.mjs` adapts `chart-level-layout.ts` for variable tag heights and
separate DOM controls with SVG leaders at the original price coordinates.
`center-layers.ts` and `center-geometry.ts` are unmodified copies from the
same revision for confirmed stroke centers and price-preserving clipping.

These TypeScript modules are from [Trend Workbench at d93677c48f1bf65dd5a8783bd8bb1f69c98102c8](https://github.com/nhovongoc0-max/trend-workbench/tree/d93677c48f1bf65dd5a8783bd8bb1f69c98102c8/work/chan-market/lib). Copyright 2026 DeFi狙击手. The widget adapter lives in `trend/analyze.ts`. The bundled browser code includes [the Apache 2.0 license](../../ui/licenses/trend-workbench/LICENSE) and [the upstream notice](../../ui/licenses/trend-workbench/NOTICE).
