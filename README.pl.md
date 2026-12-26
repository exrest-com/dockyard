<p><img src="docs/images/header-pl.webp" width="100%" alt="Dockyard: własny pasek dla Windows 11"></p>

<p align="center">
  Zastępuje pasek zadań i dokłada to, czego w Windows brakuje.<br>
  Jeden plik, 7 MB, napisany w Ruście.
</p>

<p align="center">
  <a href="https://github.com/exrest-com/dockyard/releases/latest"><b>Pobierz</b></a> &nbsp;·&nbsp;
  <a href="docs/architecture.md">Jak jest zbudowany</a> &nbsp;·&nbsp;
  <a href="docs/fans.md">Wentylatory</a> &nbsp;·&nbsp;
  <a href="docs/styles.md">Własny styl</a> &nbsp;·&nbsp;
  <a href="README.md">In English</a>
</p>

<table>
  <tr>
    <td align="center" width="400"><br><img src="docs/images/bar.svg" width="48" height="48" alt=""><br><b>Pasek i półka</b><br><sub>Programy, podgląd okien i skróty</sub><br><br></td>
    <td align="center" width="400"><br><img src="docs/images/widgets.svg" width="48" height="48" alt=""><br><b>Widgety</b><br><sub>Pogoda, muzyka i obciążenie komputera</sub><br><br></td>
    <td align="center" width="400"><br><img src="docs/images/github.svg" width="48" height="48" alt=""><br><b>GitHub</b><br><sub>Kod, zmiany i testy bez przeglądarki</sub><br><br></td>
  </tr>
  <tr>
    <td align="center" width="400"><br><img src="docs/images/fans.svg" width="48" height="48" alt=""><br><b>Wentylatory</b><br><sub>Własne krzywe dla karty NVIDIA i płyty głównej</sub><br><br></td>
    <td align="center" width="400"><br><img src="docs/images/assistant.svg" width="48" height="48" alt=""><br><b>Asystent</b><br><sub>Steruje komputerem głosem albo tekstem</sub><br><br></td>
    <td align="center" width="400"><br><img src="docs/images/center.svg" width="48" height="48" alt=""><br><b>Centrum</b><br><sub>Włączasz tylko to, czego używasz</sub><br><br></td>
  </tr>
</table>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/center-dark.webp">
  <img src="docs/images/center-light.webp" width="100%" alt="Centrum Dockyard: style, kolory i podgląd, na którym przesuwa się widgety">
</picture>

## Start

Pobierz [Dockyard.exe](https://github.com/exrest-com/dockyard/releases/latest) i uruchom na Windows 11. Pierwszego publicznego wydania jeszcze nie ma: do tego czasu [zbuduj program](#budowanie).
Centrum otworzysz z menu pod prawym przyciskiem na pasku. Po zamknięciu programu wraca pasek Windows.
Widget GitHuba i aktualizacje z Centrum potrzebują zalogowanego [GitHub CLI](https://cli.github.com).

## Budowanie

```powershell
cargo build --release
```

Testy, wydawanie i układ kodu opisuje [docs/architecture.md](docs/architecture.md), po angielsku.

## Pomoc przy projekcie

Przydadzą się zgłoszenia błędów, style i wieści, czy wentylatory działają na Twojej płycie. Jak to zrobić, opisuje [CONTRIBUTING.md](CONTRIBUTING.md), a gdzie pytać, [SUPPORT.md](SUPPORT.md), oba po angielsku. Pisać można po polsku.

## Licencja

[GPL-3.0](LICENSE). Cudze części wymienia [THIRD-PARTY.md](THIRD-PARTY.md).
Dane pogodowe: [Open-Meteo.com](https://open-meteo.com/), miejscowości: [GeoNames](https://www.geonames.org/).
