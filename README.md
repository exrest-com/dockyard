<p><img src="docs/grafika/naglowek.webp" width="100%" alt="Dockyard: własny pasek dla Windows 11"></p>

<p align="center">
  Zastępuje pasek zadań i dokłada to, czego w Windows brakuje.<br>
  Jeden plik, 7 MB, napisany w Ruście.
</p>

<p align="center">
  <a href="https://github.com/exrest-com/dockyard/releases/latest"><b>Pobierz</b></a> &nbsp;·&nbsp;
  <a href="docs/budowa.md">Jak jest zbudowany</a> &nbsp;·&nbsp;
  <a href="docs/wentylatory.md">Wentylatory</a>
</p>

<table>
  <tr>
    <td align="center" width="400"><br><img src="docs/grafika/pasek.svg" width="48" height="48" alt=""><br><b>Pasek i półka</b><br><sub>Programy, podgląd okien i skróty</sub><br><br></td>
    <td align="center" width="400"><br><img src="docs/grafika/widgety.svg" width="48" height="48" alt=""><br><b>Widgety</b><br><sub>Pogoda, muzyka i obciążenie komputera</sub><br><br></td>
    <td align="center" width="400"><br><img src="docs/grafika/github.svg" width="48" height="48" alt=""><br><b>GitHub</b><br><sub>Kod, zmiany i testy bez przeglądarki</sub><br><br></td>
  </tr>
  <tr>
    <td align="center" width="400"><br><img src="docs/grafika/wentylatory.svg" width="48" height="48" alt=""><br><b>Wentylatory</b><br><sub>Własne krzywe dla karty NVIDIA i płyty głównej</sub><br><br></td>
    <td align="center" width="400"><br><img src="docs/grafika/asystent.svg" width="48" height="48" alt=""><br><b>Asystent</b><br><sub>Steruje komputerem głosem albo tekstem</sub><br><br></td>
    <td align="center" width="400"><br><img src="docs/grafika/centrum.svg" width="48" height="48" alt=""><br><b>Centrum</b><br><sub>Włączasz tylko to, czego używasz</sub><br><br></td>
  </tr>
</table>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/grafika/centrum-ciemne.webp">
  <img src="docs/grafika/centrum-jasne.webp" width="100%" alt="Centrum Dockyard: podgląd pulpitu i przełączniki nakładek">
</picture>

## Start

Pobierz [Dockyard.exe](https://github.com/exrest-com/dockyard/releases/latest) i uruchom na Windows 11.
Centrum otworzysz z menu pod prawym przyciskiem na pasku. Po zamknięciu programu wraca pasek Windows.

## Budowanie

```powershell
cargo build --release
```

Testy, wydawanie i układ kodu opisuje [docs/budowa.md](docs/budowa.md).
