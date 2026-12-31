<p><img src="docs/images/header.webp" width="100%" alt="Dockyard: your own taskbar for Windows 11"></p>

<p align="center">
  Replaces the taskbar and adds what Windows is missing.<br>
  One file, 20 MB, written in Rust.
</p>

<p align="center">
  <a href="https://github.com/exrest-com/dockyard/releases"><b>Download</b></a> &nbsp;·&nbsp;
  <a href="docs/architecture.md">How it is built</a> &nbsp;·&nbsp;
  <a href="docs/fans.md">Fan control</a> &nbsp;·&nbsp;
  <a href="docs/styles.md">Make a style</a> &nbsp;·&nbsp;
  <a href="README.pl.md">Po polsku</a>
</p>

<table>
  <tr>
    <td align="center" width="400"><br><img src="docs/images/bar.svg" width="48" height="48" alt=""><br><b>Bar and shelf</b><br><sub>Programs, window previews and shortcuts</sub><br><br></td>
    <td align="center" width="400"><br><img src="docs/images/widgets.svg" width="48" height="48" alt=""><br><b>Widgets</b><br><sub>Weather, music and system load</sub><br><br></td>
    <td align="center" width="400"><br><img src="docs/images/github.svg" width="48" height="48" alt=""><br><b>GitHub</b><br><sub>Code, changes and checks without a browser</sub><br><br></td>
  </tr>
  <tr>
    <td align="center" width="400"><br><img src="docs/images/fans.svg" width="48" height="48" alt=""><br><b>Fans</b><br><sub>Your own curves for NVIDIA cards and the motherboard</sub><br><br></td>
    <td align="center" width="400"><br><img src="docs/images/assistant.svg" width="48" height="48" alt=""><br><b>Assistant</b><br><sub>Controls the computer by voice or text</sub><br><br></td>
    <td align="center" width="400"><br><img src="docs/images/center.svg" width="48" height="48" alt=""><br><b>Dockyard Center</b><br><sub>Turn on only what you use</sub><br><br></td>
  </tr>
</table>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/center-dark.webp">
  <img src="docs/images/center-light.webp" width="100%" alt="Dockyard Center: styles, colours and a preview on which widgets can be moved">
</picture>

## Start

Download Dockyard.exe from the [releases](https://github.com/exrest-com/dockyard/releases) and run it on Windows 11. The newest one, 0.3.0, is a beta: it works every day on our computers, but not much has been tried on others.
Right-click the bar to open Dockyard Center. When you close the program, the Windows taskbar comes back.
The interface is in English and Polish. It follows the language of Windows, and you can change it in the Program section of Dockyard Center.
The GitHub widget and updates from Dockyard Center need the [GitHub CLI](https://cli.github.com), signed in.

## Building

```powershell
cargo build --release
```

Tests, releases and the code layout are described in [docs/architecture.md](docs/architecture.md).

## Helping

Bug reports, styles, and word on whether fans work on your motherboard are all welcome. [CONTRIBUTING.md](CONTRIBUTING.md) says how, and [SUPPORT.md](SUPPORT.md) where to ask.

## Licence

[GPL-3.0](LICENSE). Parts made by others are listed in [THIRD-PARTY.md](THIRD-PARTY.md).
Weather data by [Open-Meteo.com](https://open-meteo.com/), towns from [GeoNames](https://www.geonames.org/).
