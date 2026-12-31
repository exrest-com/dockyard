# Third-party parts

Dockyard is licensed under [GPL-3.0](LICENSE). The parts below were made by others and keep their own licences.

| Part | Where | Licence |
|---|---|---|
| [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor), ported to Rust | files in `crates/board/src` that start with an MPL notice | [MPL-2.0](LICENSES/MPL-2.0.txt) |
| [PawnIO.Modules](https://github.com/namazso/PawnIO.Modules) by namazso, unmodified | `crates/board/modules` | [LGPL-2.1-or-later](crates/board/modules/COPYING) |
| [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) C API declarations | `crates/voice/src/ffi.rs` | [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0) |
| [WebView2 Loader](https://developer.microsoft.com/microsoft-edge/webview2/) by Microsoft | compiled in through `webview2-com-sys`, for the YouTube Music player | terms of the [WebView2 SDK](https://www.nuget.org/packages/Microsoft.Web.WebView2) |
| The GitHub mark from [Octicons](https://github.com/primer/octicons) | `crates/face/src/news.rs`, `icons/github.png` | [MIT](LICENSES/octicons.txt) |
| The Claude, OpenAI and Google Gemini marks from [Simple Icons](https://github.com/simple-icons/simple-icons) | `crates/face/src/limits.rs` | [CC0-1.0](https://creativecommons.org/publicdomain/zero/1.0/) |
| [Contributor Covenant](https://www.contributor-covenant.org) 2.0, with our own contact | `CODE_OF_CONDUCT.md` | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| Rust libraries | compiled into `Dockyard.exe` | [full list with licence texts](LICENSES/rust-crates.txt) |

## Data

- **Weather:** [Weather data by Open-Meteo.com](https://open-meteo.com/), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Their free API is for non-commercial use only.
- **Towns:** a selection from [GeoNames](https://www.geonames.org/), with rounded coordinates, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The file is `src/towns.csv`.

## Not included, downloaded or installed separately

- The [PawnIO](https://github.com/namazso/PawnIO) driver, GPL-2.0. You install it yourself, and only if you want motherboard and processor readings.
- Speech recognition: the sherpa-onnx library and its models. Dockyard downloads them only when you turn on local listening. They come under their own licences.

Windows, macOS, Launchpad, NVIDIA, GitHub, YouTube Music, Claude, Codex, OpenAI, Gemini and other names and logos belong to their owners. Dockyard is not affiliated with them.
