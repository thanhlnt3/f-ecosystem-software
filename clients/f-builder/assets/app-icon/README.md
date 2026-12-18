# VietBuilder app icon

A white **V** with a small yellow spark on a rounded tile in V-Eco's teal (`#14957f` to
`#0b5247`). The interface uses the same accent (`theme::BRAND`, `#0f6b5c`), as do the V-Eco web
pages.

## Geometry

A 512-unit tile with 110-unit corners; the V is one polygon with 10-unit rounded joins; the spark is an
eight-point polygon. `f-builder.svg` is the master; every other file is rendered from the same
geometry.

## Files

- `f-builder.svg`: the master SVG (also the hicolor scalable icon). `feco-server` also embeds it
  (`services/feco-server/src/ui_prefs.rs`, `/images/vietbuilder.svg`), so `.dockerignore` keeps this
  directory in the Docker build context: update both if you move or rename it.
- `f-builder-1024.png`: 1024 px render of the tile.
- `f-builder.icns`: macOS bundle icon (still the earlier F artwork: regenerate it on a Mac with `packaging/icons.sh`).
- `f-builder.ico`: Windows icon (16, 20, 24, 32, 40, 48, 64, 128, 256).
- `hicolor/<size>/apps/io.github.thanhlnt3.f-builder.png` (16–512) and
  `hicolor/scalable/apps/io.github.thanhlnt3.f-builder.svg`.

## Regenerate

`packaging/icons.sh` renders every file from the SVG (needs resvg). The app draws the SVG itself
at the exact pixel size; the window icon is the 256 px PNG.
