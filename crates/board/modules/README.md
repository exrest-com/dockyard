# PawnIO modules

Unmodified files from the [PawnIO.Modules 0.2.12](https://github.com/namazso/PawnIO.Modules/releases/tag/0.2.12) release
(`release_0_2_12.zip`, SHA-256 `09698897ce19b92f1043a2e322cfcf0b1fe823e0b576971b178a65244fb0af9d`).
Their author is namazso, the licence is LGPL-2.1-or-later ([COPYING](COPYING)), and the source code is at the same address.

| File | Used for |
|---|---|
| `LpcIO.bin` | monitoring chips on the motherboard |
| `AMDFamily17.bin` | temperature of AMD processors since Zen |
| `IntelMSR.bin` | temperature of Intel processors |

The driver only runs modules signed by the author, so a tampered file simply will not load.
You can use a newer release, though: replace the files and rebuild the program.
