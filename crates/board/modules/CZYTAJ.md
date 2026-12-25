# Moduły PawnIO

Niezmienione pliki z wydania [PawnIO.Modules 0.2.12](https://github.com/namazso/PawnIO.Modules/releases/tag/0.2.12)
(`release_0_2_12.zip`, SHA-256 `09698897ce19b92f1043a2e322cfcf0b1fe823e0b576971b178a65244fb0af9d`).
Autorem jest namazso, licencja to LGPL-2.1-or-later ([COPYING](COPYING)), a kod źródłowy leży pod tym samym adresem.

| Plik | Do czego |
|---|---|
| `LpcIO.bin` | układy pomiarowe na płycie głównej |
| `AMDFamily17.bin` | temperatura procesorów AMD od Zen |
| `IntelMSR.bin` | temperatura procesorów Intel |

Sterownik wykonuje tylko moduły z podpisem autora, więc podmieniony plik po prostu się nie załaduje.
Można za to podać nowsze wydanie: wystarczy podmienić pliki i przebudować program.
