# Attribution & Bundled Assets

Every third-party library, font, icon set, and visual asset shipped in this repository is audited for redistribution compatibility. See [`THIRD_PARTY_NOTICES`](THIRD_PARTY_NOTICES) for full license texts and notices.

## Fonts (`crates/drawcraft-core/assets/fonts/`)

| Family | Source / Foundry | License | Files |
| :--- | :--- | :--- | :--- |
| `Assistant` | Google Fonts / Excalidraw bundle | SIL OFL-1.1 | `Assistant-Regular.woff2` |
| `Cascadia` | Microsoft Cascadia Code | SIL OFL-1.1 | `CascadiaCode-Regular.woff2` |
| `ComicShanns` | Shannon Miwa / Excalidraw bundle | MIT | `ComicShanns-Regular-*.woff2` |
| `Excalifont` | Your Own Font Foundry / Excalidraw | SIL OFL-1.1 | `Excalifont-Regular-*.woff2` |
| `Liberation` | Liberation Sans / Red Hat | SIL OFL-1.1 | `LiberationSans-Regular.woff2` |
| `Lilita` | Lilita One / Google Fonts | SIL OFL-1.1 | `Lilita-Regular-*.woff2` |
| `Nunito` | Vernon Adams / Google Fonts | SIL OFL-1.1 | `Nunito-Regular-*.woff2` |
| `Virgil` | Ellinor Rapp / Excalidraw | SIL OFL-1.1 | `Virgil-Regular.woff2` |

## Application Icons (`crates/drawcraft-app/assets/` & `crates/drawcraft-app/src/icons.rs`)

- App icons (`app_icon.svg`, `app_icon_48.png`, `app_icon_128.png`, `app_icon_256.png`, `app_icon_512.png`): DrawCraft project assets, licensed under `MIT` alongside the repository.
- Toolbar & UI vector icons: derived from **Tabler Icons** (`MIT`) and **Font Awesome Free** (`CC BY 4.0`).

## Documentation Screenshots (`docs/images/`)

- `docs/images/*.png` and `docs/images/*.svg` are rendered directly from DrawCraft's own test scenes (`crates/drawcraft-core/tests/*.drawcraft`) using `drawcraft-cli` and `drawcraft` (`MIT`).

## Upstream Algorithms

- Scene schema, bindings, elbow routing, snapping, and frame behavior: clean-room Rust port informed by [Excalidraw](https://github.com/excalidraw/excalidraw) (`MIT`).
- Procedural hand-drawn outlines and hachure fills: ported from [Rough.js](https://github.com/rough-stuff/rough) (`MIT`) and [perfect-freehand](https://github.com/steveruizok/perfect-freehand) (`MIT`).
