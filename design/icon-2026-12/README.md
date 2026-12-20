# App icon sources

The ReVault shield (green, with the door slit) as hand-built SVG masters, and the scripts that turn
them into every icon the app ships. Everything here runs headless; nothing opens a window.

```
src/sello-negro/
  AppIcon.icon/   Icon Composer document (icon.json + layer SVGs: glow / shield / slit). macOS 26+
                  renders it with Liquid Glass; open it in Icon Composer to tweak the glass.
  px16/20/24/32.svg   hand-hinted small sizes (sides and the slit's straight edge on whole pixels)
  flat-under.svg, flat-over.svg   depth for the flat assets only (shadow under, light edge over)
  mark.svg        the sidebar mark: the two paths src/lib/ui/Seal.svelte draws
tools/
  shield-geo.mjs  the geometry: curvature-continuous corners, slit on the vertical axis
  shield.mjs      writes src/sello-negro/ from that geometry
  build.mjs       src -> out/sello-negro/ (gitignored)
  banner.mjs      .github/assets/banner.png from the built icon
  chrome.mjs      headless Chrome over CDP, the rasteriser
```

## Regenerate

macOS with Xcode 26+ (`ictool`, `iconutil`) and Google Chrome; no npm packages.

```bash
node design/icon-2026-12/tools/shield.mjs        # only after changing the geometry
node design/icon-2026-12/tools/build.mjs
cp -R design/icon-2026-12/out/sello-negro/tauri/* src-tauri/icons/
cp design/icon-2026-12/out/sello-negro/static/favicon.png static/
node design/icon-2026-12/tools/banner.mjs        # needs pnpm install (font)
```

`build.mjs` writes `out/sello-negro/`:

| Path | Frames |
| --- | --- |
| `tauri/AppIcon.icon` | macOS 26+ (listed in `bundle.icon`; Tauri compiles it with `actool` into `Assets.car`) |
| `tauri/icon.icns` | macOS 13-25 fallback: 16, 32, 128, 256, 512 at @1x and @2x (16 and 32 px from the hinted masters, the rest on the classic 824/1024 grid) |
| `tauri/icon.ico` | Windows: 16, 20, 24, 32, 40, 48, 64, 96, 128, 256 (PNG entries; 16-32 px hinted) |
| `tauri/*.png` | 32x32, 64x64, 128x128, 128x128@2x, icon.png (512): Linux bundles and the window icon |
| `static/favicon.png` | the web build's tab icon (64) |
| `preview/` | Apple's renders of all six appearances and of 16-512 px, for review |
