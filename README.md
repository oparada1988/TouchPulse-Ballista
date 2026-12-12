# TouchPulse for Ballista (Native Rust)

<img src="assets/thumbnail.png" width="1000" height="360" alt="TouchPulse Store Banner" />

**TouchPulse** is a native Rust panoramic Touch Strip dashboard plugin built specifically for **[Ballista](https://github.com/oparada1988/Ballista)** on the **Elgato Stream Deck + (`800×100`, 4 dials)** and **Stream Deck + XL (`1200×100`, 6 dials)**.

Every widget renders onto a **fully transparent RGBA overlay**, letting Ballista's native static and animated Touch Strip wallpapers shine cleanly underneath on both the Studio Canvas and physical hardware.

---

## Highlights

- **Pure Transparent Overlay Compositing**: Zero internal wallpaper overrides — configure any static PNG/JPG or animated GIF/WebP/APNG Touch Strip wallpaper directly in Ballista and TouchPulse composites crisply above it with unpremultiplied alpha.
- **Native Rust Performance**: Zero Python/venv/RPyC overhead, zero disk frame writes (`SetFrame` RGBA streaming), dirty-rect partial updates for the animating Media Visualizer section, and `device_sleep` idle pausing (`0%` CPU when locked or asleep).
- **Stream Deck + & Stream Deck + XL Native Layouts**:
  - **Stream Deck + (`800×100`, 4 dials)**: Section A (`200px`, Dial 1), Section B (`400px`, Dials 2 & 3), Section C (`200px`, Dial 4).
  - **Stream Deck + XL (`1200×100`, 6 dials)**: Proportional Section A (`300px`, Dials 1 & 2), Section B (`600px`, Dials 3 & 4), Section C (`300px`, Dials 5 & 6).
- **10 Modular Widgets** across 3 sections (Full `100px` or Split `2×50px` — up to 6 concurrent live widgets):
  1. **Media Player**: Async `zbus` MPRIS2 monitor (auto-detect or lock per slot), cached album artwork, Spotify source badge, marquee song/artist titles, playback progress bar, **Stepped Equalizer Bars** & **Flowing Wave Curves** visualizers (Ballista Accent / Solid / 3-Color Gradient), and a 3-second **Volume HUD**.
  2. **CPU Usage**: Percentage, Percentage + Process Count, or Live Activity Graph (direct Linux `/proc/stat`).
  3. **RAM Usage**: Percentage, Used / Total GB, or Live Memory Graph (direct `/proc/meminfo`).
  4. **Disk Usage**: Host partition selector (`/proc/mounts` + native `statvfs`), Percentage Used, Used / Total GB, or Mini Space Bar Graph.
  5. **Network Activity**: Real-time RX/TX throughput (Bytes/s or Bits/s) and Live Bandwidth Graph (`/proc/net/dev`).
  6. **Live Weather**: Zero-API-key Open-Meteo city search, WMO condition icons, temperature (`°F` / `°C`), and configurable refresh intervals.
  7. **World Clock**: 15 preset cities + any custom IANA timezone (`chrono-tz`), **Digital** or **Analog** round clock face, and local offset / day indicator.
  8. **Stacked Date & Time** *(Full mode)*: Dual-line date and digital clock with independent typography.
  9. **Time**: 12-hour / 24-hour digital clock with optional seconds and full font/color/outline styling.
  10. **Date**: Accent calendar day tile, weekday, customizable format strings, and tap/press desktop Calendar launch.
- **Seamless Profile Compatibility**: Preserves plugin ID `com_oparada_TouchBarInfo` and existing TouchPulse slot settings for effortless one-click updates in **Ballista Store**.

---

## Hardware Dial & Touch Controls

- **Section A / C (4-dial Stream Deck +)**:
  - **Full Mode**: Dial turns & clicks control the assigned widget.
  - **Split Mode**: **Double-click** toggles active focus between Top and Bottom sub-slots with a glowing accent highlight; **single-click** or **turn** controls the focused sub-slot.
- **Section A / C (6-dial Stream Deck + XL)**:
  - **Split Mode**: Left dial controls the **Top** sub-slot; right dial controls the **Bottom** sub-slot directly.
- **Section B (Center)**:
  - **Full Mode**: Left dial controls Track Prev/Next & Play/Pause (configurable); Right dial controls Volume & Mute with on-strip Volume HUD.
  - **Split Mode**: Left dial controls the **Top** sub-slot; Right dial controls the **Bottom** sub-slot.
- **Direct Touchscreen Tap**: Tap any section (or Top/Bottom half in Split Mode) to trigger that widget's primary action (Play/Pause media, launch Calendar, refresh Weather, toggle clock/mode, etc.).
- **Global Plugin Settings (`⚙`)**: Switch between **18 FPS (Recommended)** and **30 FPS (High Refresh Rate)** live without restarting Ballista.

---

## Building & Testing

```bash
cargo test
./build-package.sh
```

Generate transparent & composited visual preview PNGs:

```bash
cargo run -- --generate-assets
```

---

## License

Licensed under **GNU GPL-3.0-or-later**. See [LICENSE](LICENSE).
Weather and system icons in `assets/` are licensed under Apache-2.0 (see [assets/Attribution.txt](assets/Attribution.txt)).
