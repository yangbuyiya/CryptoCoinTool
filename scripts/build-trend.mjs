import { build } from 'esbuild';

await build({
  entryPoints: ['trend/analyze.ts'], outfile: 'ui/generated/trend-engine.mjs',
  platform: 'browser', target: 'es2022', format: 'esm', bundle: true, minify: true,
  banner: { js: '/*! Trend Workbench · Copyright 2026 DeFi狙击手 · Apache-2.0 · licenses/trend-workbench/ */' },
});
