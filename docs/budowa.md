# Jak jest zbudowany Dockyard

Opis dla osób, które chcą zajrzeć do środka. Krótkie przedstawienie programu jest w [README](../README.md).

## Co potrafi

- **Pasek i półka**: otwarte programy z podglądem okien, skróty przeciągane prosto z pulpitu.
- **Okienka**: Start, wyszukiwarka, kalendarz, ukryte ikony.
- **Centrum sterowania**: sieć, głośność, mikrofon i jasność; kółko myszy nad ikonami sieci i dźwięku zmienia
  głośność bez otwierania okienka, a nad widgetem muzyki ścisza sam odtwarzacz.
- **Widgety**: pogoda, muzyka, zmiany z GitHuba, obciążenie i temperatury komputera.
- **GitHub w okienku**: kod, pull requesty z różnicami w plikach, zgłoszenia, testy z logami i wydania, bez przeglądarki. Przycisk w rogu otwiera to samo miejsce w dużym oknie.
- **Centrum Dockyard**: w działach Nakładki i Widgety każdą z tych części można włączyć i wyłączyć na podglądzie pulpitu. Wentylatory
  pokazują odczyty karty graficznej i pozwalają sterować jej wentylatorami według własnych krzywych (na razie tylko NVIDIA, domyślnie wyłączone).
  Drugi przełącznik czyta temperatury i obroty z płyty głównej i procesora oraz pozwala przejąć od BIOS-u wybrane gniazda wentylatorów
  i pompki (układy Nuvoton). Potrzebuje sterownika [PawnIO](https://pawnio.eu).
  Program zbiera resztę: asystenta, autostart i aktualizacje. Pogodę i muzykę ustawia się w Widgetach. Nowy dział to jeden wpis w `SECTIONS`
  w `ui/center.js`.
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

## Wydawanie i aktualizacje

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File narzedzia\wydaj.ps1 -Wersja 0.2.0 -Sprawdz
powershell -NoProfile -ExecutionPolicy Bypass -File narzedzia\wydaj.ps1 -Wersja 0.2.0
```

Pierwsze polecenie tylko mówi, co by się stało. Drugie, z czystego `main` zgodnego z GitHubem, podnosi numer wersji, uruchamia
testy, buduje program i publikuje wydanie z plikiem `Dockyard.exe`. „Co nowego” powstaje z tytułów commitów od poprzedniego
wydania, więc warto pisać je zrozumiale.

Działający Dockyard sprawdza wydania krótko po starcie, co 12 godzin i przy otwarciu Centrum. Gdy jest nowsza wersja, w menu
Centrum pojawia się kropka, a w dziale Program przycisk „Zaktualizuj”. Dopiero kliknięcie pobiera plik, porównuje go z sumą
kontrolną z GitHuba, próbuje uruchomić i podmienia. Program uruchamia się wtedy od nowa, a gdy coś się nie uda, zostaje poprzedni.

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
| `crates/fans` | wentylatory: krzywe, zabezpieczenia i usługa, która zmienia obroty |
| `crates/board` | płyta główna i procesor przez PawnIO: odczyt i obroty gniazd; częściowo na licencji MPL-2.0, moduły w `modules` na LGPL-2.1 |
| `crates/pipe` | rozmowa dwóch procesów Dockyarda przez nazwany potok |
| `crates/github` | zmiany i wnętrze repozytoriów, tylko do odczytu, przez program `gh` |
| `narzedzia` | podgląd stron bez uruchamiania programu, podmiana działającego programu, wydawanie, pomiary |
| `docs` | ten opis, [sterowanie wentylatorami](wentylatory.md) i grafiki do README |

Zasady pracy, pułapki i to, czego jeszcze nie sprawdzono na żywo, są w [AGENTS.md](../AGENTS.md).

## Żeby zostało lekkie

Cały program to jeden proces stron na wszystkie okna, ok. 200 MB. Usługa wentylatorów działa tylko przy włączonym sterowaniu albo odczycie płyty. Nowa rzecz dokłada kilka megabajtów, jeśli trzyma się tych zasad:

- Okno powstaje przez `page::window`. Inaczej dostaje własny proces, czyli kolejne 25–45 MB.
- Okienko otwierane z paska dopisuje się do `Popup`, a wtedy samo zasypia po schowaniu.
- To, co rusza się przez cały dzień, idzie przez `ui/pace.js`. Zwykła animacja CSS bez końca rysuje się z każdym odświeżeniem ekranu.
- Zdarzenia dla jednego okna wysyła `emit_to`, a strona słucha ich ze swoją etykietą. `emit` budzi wszystkie okna.
- Plików z `ui` nie zmniejszamy (minifikacja). W programie i tak leżą spakowane, a zysk to ok. 27 KB z 7 MB. Mierzone 25 grudnia 2026.

## Ustawienia

Leżą w `%APPDATA%\app.polka.launcher\config.json`. Folder ma dawną nazwę programu, żeby po zmianie na Dockyard
nikt nie stracił ustawień ani zalogowanych kont. Tak samo zostaje identyfikator `polka:muzyka` w zapisanych skrótach.
