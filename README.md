# Dockyard

Własny pasek dla Windows 11, napisany w Ruście i Tauri. Zastępuje pasek systemowy i dokłada do niego to,
czego w Windows brakuje:

- **Pasek i półka**: otwarte programy z podglądem okien, skróty przeciągane prosto z pulpitu.
- **Okienka**: Start, wyszukiwarka, kalendarz, ukryte ikony.
- **Centrum sterowania**: sieć, głośność, mikrofon i jasność; kółko myszy nad ikonami sieci i dźwięku albo nad
  widgetem muzyki zmienia głośność bez otwierania okienka.
- **Widgety**: pogoda, muzyka, zmiany z GitHuba, obciążenie i temperatury komputera.
- **GitHub w okienku**: kod, pull requesty z różnicami w plikach, zgłoszenia, testy z logami i wydania, bez przeglądarki.
- **Centrum Dockyard**: każdą z tych części można włączyć i wyłączyć na podglądzie pulpitu.
- **Asystent**: rozmowa i sterowanie komputerem głosem albo tekstem, z pytaniem o zgodę przy poważnych krokach.

## Budowanie

Potrzebne są Windows 11, Rust i Visual Studio Build Tools (C++).

```powershell
cargo build --release
.\target\release\dockyard.exe
```

Prawy przycisk na pasku otwiera menu, a w nim centrum Dockyard. Otwiera je też ponowne uruchomienie programu,
więc jest do niego droga nawet przy wyłączonym pasku i półce. „Zamknij Dockyard” kończy program, a po awarii
pasek systemowy wraca sam: pilnuje tego drugi, malutki proces.

```powershell
cargo test --workspace
```

Testy, które ruszają prawdziwe okna, konta albo mikrofon, są oznaczone `#[ignore]` i trzeba je włączyć osobno.

## Co gdzie leży

| Folder | Zawartość |
|---|---|
| `src` | program: okna, pasek, półka, okienka, widgety |
| `ui` | wygląd: HTML, CSS i JavaScript bez frameworka; kolory w `ui/theme.css` |
| `crates/desktop` | czytanie ekranu i sterowanie oknami dla asystenta, ocena ryzyka i zgody |
| `crates/link` | serwer MCP (`Dockyard.exe --mcp`), przez który sterują inne aplikacje |
| `crates/chat`, `crates/codex` | rozmowa przez Claude Code i przez Codex |
| `crates/voice` | słuchanie i mówienie na komputerze, bez internetu |
| `crates/controls` | głośność, jasność, Wi-Fi, Bluetooth, muzyka, obciążenie |
| `crates/github` | zmiany i wnętrze repozytoriów, tylko do odczytu, przez program `gh` |

## Ustawienia

Leżą w `%APPDATA%\app.polka.launcher\config.json`. Folder ma dawną nazwę programu, żeby po zmianie na Dockyard
nikt nie stracił ustawień ani zalogowanych kont. Tak samo zostaje identyfikator `polka:muzyka` w zapisanych skrótach.
