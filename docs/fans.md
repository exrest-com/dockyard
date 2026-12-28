# Fan and pump control, temperature readings

State on 25 December 2026: **control of NVIDIA cards, readings from the motherboard and processor, and control of the motherboard headers are built
and off by default**. On the test computer the service runs and the gauges show temperatures.
**Nobody has yet confirmed a speed change on the motherboard headers on real hardware.** What is left is in “Order of work” at the end.

## What is built

| File | What it does |
|---|---|
| `crates/fans/src/engine.rs` | decisions: curve, hysteresis, alarm, returning a fan, giving way to another program |
| `crates/fans/src/nvidia.rs` | the card through NVML; the only place that changes its speeds |
| `crates/fans/src/server.rs`, `client.rs` | the conversation between the program and the service, and its pace |
| `crates/fans/src/service.rs` | the `DockyardFans` Windows service: installing, removing, running |
| `crates/fans/src/journal.rs` | the list of fans we hold, kept on disk in case of a crash |
| `crates/fans/src/lazy.rs` | the card is opened only when someone wants to control it |
| `crates/fans/src/machine.rs` | motherboard and processor in the service, on a separate thread with its own `Engine`: a hung motherboard driver must not stop the card from being watched |
| `crates/board` | reading the motherboard and processor and changing header speeds through PawnIO, with the modules in `modules` |
| `src/fans/games.rs` | games during which we close PawnIO |
| `src/fans.rs` | settings, the thread that looks after the conversation, and the `fans_*` commands for Dockyard Center |
| `ui/heat.js` | the Fans section (Wentylatory): the conversation with Rust, unsaved changes, and going between the overview and a fan |
| `ui/heat-overview.js`, `ui/heat-fan.js` | what the two levels show |
| `ui/heat-curve.js` | the curve as a chart and as numbers, and its small picture on a tile |
| `ui/heat-common.js` | what the fields from Rust mean, in words. The tile, the switch and the captions all take it from there, so they agree |

- A new source (motherboard, AMD, USB) is one more implementation of `Source`: `read`, `set` and `release`. The safety rules are shared and stay in `engine.rs`.
- The service is a copy of `Dockyard.exe` in `Program Files\Dockyard`, started with `--fans`. After a program update the old copy stays. After every
  change in how `crates/fans` or `crates/board` behaves, raise `VERSION` in `crates/fans/src/lib.rs`, and Dockyard Center will ask for a refresh on its own.
- The motherboard and the card are two independent switches and one service. The card's curves do not listen to motherboard sensors, so that losing the reading during
  a game does not raise the card's speeds. The other way round is allowed: a case fan can follow the card.

### What the page may say

- `speed` is the duty that was **set**, on the card and on the motherboard. Only `rpm` is measured. The page writes “ustawione 41%”, never “41% of the revolutions”.
- `rpm: 0` means that a card fan stands, but for a header it means no signal. `rpm: null` is a missing reading, not a zero. A header that gave a signal before and lost it is named separately, because that fan may have stopped.
- `hands` says who has the card while Dockyard is off. `manual` is then another program, for example MSI Afterburner, except for a few seconds after we let go.
- `wish` comes from the service. It counts with the smoothed temperature, so it can differ from the chart by a few percent. While a header spins up for a trial it is always 100, and right after a save it still belongs to the old curve. In both cases the page works the number out by itself.
- An answer older than 8 seconds says nothing about now, neither on the page (`STALE` in `ui/heat.js`) nor in the program (`STALE` in `src/fans.rs`). Numbers then turn into dashes.

### Motherboard headers

- The second switch turns on readings only. Each header stays with the BIOS until a person turns it on separately (“Steruje Dockyard”).
- “Rozkręć na chwilę” (spin up briefly) gives one header 100% for 6 seconds, so that you can tell by ear which fan it is. There is no other way: the motherboard knows that something
  is connected only when it gets a speed signal. **Zero RPM does not mean an empty header.** Splitters and some pumps give no signal.
- “To pompka” (this is a pump) is marked by a person when the pump is plugged into a different header than the motherboard's description suggests (`pumps` in the settings). The program cannot tell on its own.
- Lowest duty: pump 60%, a header without a speed signal or without a known name 40%, the rest 30%. From 95°C on the processor all our headers go to full speed.
- A fan that was spinning under our control and stopped gets 100%, and after that never goes that low again.
- The processor temperature is smoothed (a few seconds) so that short spikes do not jerk the speeds. From 85°C it counts immediately.
- The settings from before the change are in `%ProgramFiles%\Dockyard\gniazda-przedtem.json`, and the list of headers we hold is in `gniazda.txt`. Both files are created
  before the first change and disappear once the headers are returned. After a crash the service uses them to return the headers before it does anything else.
- For a game, on switching off and at the end we return the headers first, and only then close PawnIO.
- We do not take over a header that another program controls. Overheating is the exception: the header then gets 100%, and after cooling down it goes back to that program
  with its speeds. The card works the same way.
- **Manual mode does not yet mean that someone is in control.** A BIOS can leave headers that way from startup and never look at them again
  ([LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) and [nct6687d](https://github.com/Fred78290/nct6687d) mention it
  too). Version 3 of the service took this for another program and gave way forever, so headers turned on by a person did nothing.
  Now a header belongs to someone else if its speed is changed while we watch (`Trace` in `machine.rs`), or if it is manual and a known program is running
  (`src/fans/rivals.rs`). After four identical readings the header is free. Later it goes back exactly as it was, manual mode included.
- When someone claims a header we already hold (more than 3 changes in a minute, or in a quarter of an hour if it was manual), we give way until a person turns it off
  and on again, or until the known program ends.
- If the service died during such overheating, then on chips with banks the header stays at 100% until the computer restarts, because it is not known
  what to go back to.
- When headers refuse to go back, we keep trying: three times every 10 s, then once a minute. Dockyard Center says so even with the switch off and during a game
  (it checks whether the `gniazda.txt` file still exists).
- After sleep the processor may answer alone, without the chip on the motherboard. As long as we hold headers, we then open the motherboard again. Measurements that went out
  after sleep are turned back on, because without them the chip does not even let us return a header.
- After the computer restarts we do not write old settings if the BIOS already controls the header: they may have been changed there.
- Known limits: after a crash and a restart a manual header gets the settings from before the crash, not new ones from the BIOS, because there is no way to see
  whose they are. The processor alarm is 95°C, while some X3D processors slow down at about 90°C already (the usual curve gives 100% from 85°C). On motherboards with two
  Nuvoton chips, returning headers after a crash waits until both answer.
- We can control Nuvoton chips: NCT6686D, NCT6687D and NCT6687DR on MSI motherboards, and the NCT6771F–NCT6799D, NCT6701D and NCT610xD family.
  ITE chips and NCT6683D are read only. **None of these writes has been checked on real hardware.**
- On some newer MSI motherboards with NCT6687D, “Obudowa 1–6” (case fans 1–6) sit on other inputs (9–16). The header can then be turned on, but nothing will change.
- The processor temperature also goes to the gauges on the bar (`cpu_heat` in `src/fans.rs`).
- A test build (`cargo build` without `--release`) does not connect to the service and does not install it.
- Thresholds: alarm 2°C below the highest temperature reported by the card, full speed after two readings without a temperature, fans returned
  after 15 s of silence from the program, the service restarted after hanging for 20 s.
- Overheating matters more than another program: during an alarm Dockyard takes the fan even if someone else controls it.
- A service that could not return a fan ends on purpose as if it had crashed. Windows then restarts it until it succeeds.

## Goals

- Control of fans, pumps and curves from Dockyard, with temperature readings.
- It should work on different computers.
- **Off by default.** A switch turns it on, with a note that some games may have a problem with it.
- As efficient as possible, without extra programs in the background, and still useful.
- A separate curve for each fan and a choice of the temperature it follows (processor, card, water or the highest of several).

## Three ways to the hardware

| What | How | Extra driver | Risk with games |
|---|---|---|---|
| Graphics card | the manufacturer's library, already part of the card's driver | no | none found |
| Pumps and coolers on USB | HID, each model separately | usually not | none found |
| Fans and pump on the motherboard, processor temperature | PawnIO | yes | yes, see below |

In Dockyard Center these should be **two separate switches**: graphics card (without the warning about games) and motherboard and processor
(with the warning). Both start switched off.

### Graphics card

- **NVIDIA:** NVML, `C:\Windows\System32\nvml.dll`, loaded dynamically. Reading works without administrator rights, changing
  [needs them](https://github.com/HackTestes/NVML-GPU-Control). Functions: `nvmlDeviceGetNumFans`, `nvmlDeviceGetMinMaxFanSpeed`,
  `nvmlDeviceSetFanSpeed_v2` (switches the fan to manual), `nvmlDeviceSetDefaultFanSpeed_v2` (back to automatic).
  [Documentation](https://docs.nvidia.com/deploy/nvml-api/latest/api/group__nvmlDeviceCommands.html). There is also
  [a report](https://forums.developer.nvidia.com/t/nvmldevicesetdefaultfanspeed-v2-does-not-resume-fan-speed-algorithm-please-fix/214430)
  that going back to automatic did not always work, so this has to be checked live.
- **AMD:** [ADLX](https://gpuopen.com/manuals/adlx/adlx-_d_o_x__i_a_d_l_x_manual_fan_tuning/) (MIT licence), `amdadlx64.dll`. It has a curve
  with several points, ranges, and a way to ask whether the card supports it. It is not known whether changes need administrator rights.
- **Intel:** [IGCL](https://github.com/intel/drivers.gpu.control-library), `ctlEnumFans`, `ctlFanSetSpeedTableMode`, `ctlFanSetDefaultMode`.
- The program checks which card is in the computer. If there is no driver or the card does not support this, it says so and touches nothing.

### Motherboard and processor: PawnIO

- [PawnIO](https://github.com/namazso/PawnIO) is an open, signed driver that runs only signed modules.
  [FanControl](https://github.com/Rem0o/FanControl.Releases) and [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) use it.
- WinRing0 is out: it has a vulnerability and [Defender blocks it](https://www.osnews.com/story/141916/winring0-why-windows-is-flagging-your-pc-monitoring-and-fan-control-apps-as-a-threat/).
  A driver of our own is out too: manufacturers' programs have such drivers and [vulnerabilities keep being found in them](https://splintersfury.github.io/KernelSight/driver-types/vendor-utility).
- Only an administrator and the system can open the `\\?\GLOBALROOT\Device\PawnIO` device. The conversation is `DeviceIoControl`, type `41394`:
  `0x821` loads a module, `0x841` runs a function (32 bytes of name, then 64-bit numbers).
- Modules needed from [PawnIO.Modules](https://github.com/namazso/PawnIO.Modules/releases) (0.2.12, `release_0_2_12.zip`, 83,556 bytes, LGPL-2.1):
  `LpcIO.bin` (chips on the motherboard), `AMDFamily17.bin` and `IntelMSR.bin` (processor temperature). They are
  in `crates/board/modules` together with their licence, and they go inside the program.
- Support for the chips (Nuvoton, ITE and others) is best ported from LibreHardwareMonitor. The MPL-2.0 licence then stays in the ported files.
  It knows about 300 motherboards by name. For Rust there are the recent and little-tested [pawnio-rs](https://github.com/latence-labs/pawnio-rs) (without NCT6687D)
  and [fancontrol-rs](https://github.com/Leyukaka/fancontrol-rs) (with NCT6687D), both under licences that allow using the code.
- PawnIO is installed by a person, from the official source (Dockyard Center has a button to pawnio.eu): `winget install namazso.PawnIO`, version **2.2.0** or later.
  We do not ship the driver with the program (GPL-2.0).
- Before using the bus, take the shared locks so as not to get in the way of other programs:
  `Global\Access_ISABUS.HTP.Method`, `Global\Access_PCI`, `Global\Access_EC`.

### Games

- **FACEIT** blocked older versions because of the certificate. With 2.2.0 [the problem went away](https://github.com/Rem0o/FanControl.Releases/issues/4114).
- **Battlefield 6:** there are [reports](https://github.com/Rem0o/FanControl.Releases/issues/4120) that the game closes while a program with PawnIO is running. According to
  [one comparison](https://github.com/Diorser/LiteMonitor/pull/636) the cause is using the driver, not having it installed.
- **Valorant:** there is neither a confirmed block nor confirmation that it works.
- So for the duration of a game with such protection we close the PawnIO handle. The card is still controlled, and the motherboard headers go back
  to the BIOS settings for that time.
- If the PawnIO driver hung right before a game, the handle would stay open despite the “Odłączone” (disconnected) label. We cannot fix that on our side.
- We check the list of games every 3 seconds and come back 20 seconds after the game is gone. The list is short and based on reports, not on tests.

## Design rules

1. **A separate, small process with elevated rights**, because Dockyard runs as an ordinary user. The simplest way is the same `Dockyard.exe` with the `--fans` argument,
   as a Windows service. The guard (`--guard`) already works in a similar way and takes about 2 MB.
2. **Installed with one UAC prompt**, only after the switch is turned on. The service file has to be in `Program Files`. A service started from a folder
   the user can write to would give system rights to any program.
3. **The service starts when Dockyard connects to it and ends together with it.** With the switch off there is no extra process at all.
4. **A named pipe for the conversation**, only for the signed-in user and without network access. It accepts only curves and the choice of sensor,
   with limited size and full validation. Never addresses or ports.
5. A shared model: a list of sensors (`id`, name, temperature) and a list of fans (`id`, name, speed, lowest and highest value, curve, sensor).
   The card, the motherboard and USB are separate sources behind one interface, with a fake source for tests.

### How it works day to day

- Read every 1–2 s, change speeds only when needed, with a hysteresis of a few degrees.
- When a chip on the motherboard can remember a curve itself, the curve can be stored there. It then works without the program, but usually follows motherboard sensors only.
- One program per fan. If MSI Afterburner, FanControl or a manufacturer's program is already in control, we warn and stay out of it.

### Safety, without exceptions

- A pump never stops. Every fan has a lowest value that the curve cannot go below.
- The temperature reading disappears or it gets too hot: speeds go up.
- Before the first change we save what was there. After switching off, closing, losing the connection or a crash, the earlier state comes back.
  A manual setting stays in the hardware after the process dies, so after a crash the service has to get up on its own and clean up.
- After the computer sleeps and wakes, the state has to be set again.

## The test computer

- **Card:** GeForce RTX 5070, two fans, 30–100% in manual mode. Measured through NVML without changing anything. Reading the temperature and both
  fans takes about 0.3 ms.
- At idle the card is at about 50°C with its fans stopped. That is why the usual curve leaves them to the card below 55°C: manual mode cannot go under 30%.
- **Motherboard:** MSI X670E GAMING PLUS WIFI (MS-7E16). The chip is NCT6687D, checked live: six temperatures and eight headers, a reading takes
  about 2 ms. The processor fan, “Obudowa 1” and “Obudowa 5” report speeds. The pump and “Obudowa 2, 3, 4, 6” report zero, although they are not empty. The addresses are right for this motherboard ([a report from someone with the same one](https://github.com/Fred78290/nct6687d/issues/161)), so the motherboard
  simply gets no signal from there. Nobody has compared the header names with the labels on the board: “Rozkręć na chwilę” will help.
- **The headers on this motherboard are manual from startup**, although no fan program is running. The record
  in `gniazda-przedtem.json` confirmed it: all eight had the manual mode bit set and fixed speeds, 35% or 40%.
- **Processor:** Ryzen 7 9800X3D. Reading through `AMDFamily17` works and agrees with what the motherboard reports.
- **Pump:** no cooler is visible on USB, and the pump header on the motherboard shows no speed.
- **PawnIO:** 2.2.0.

## Order of work

1. ~~Model, curves, hysteresis and safeguards, with tests on fake hardware.~~
2. ~~Service, installation, pipe and cleaning up after a crash.~~
3. NVIDIA: the code is there and works on the test computer. **Left to check:** speeds follow the curve, the card goes back to automatic after the switch
   is turned off, and the same after killing the program, killing the service and putting the computer to sleep.
4. ~~Dockyard Center: switches, fans with curves and a choice of temperature.~~
5. PawnIO. ~~Readings, the switch with a warning, and recognising games.~~ Works with Nuvoton and ITE chips and with AMD processors since Zen and Intel, but on
   real hardware only NCT6687D and the Ryzen have been checked. `cargo run --offline -p board --example sensors` as administrator prints the readings alone.
   ~~Changing header speeds.~~ **Left:** turning on a header for the first time, which a person does (best “Rozkręć na chwilę” on a case header,
   not on the pump), then the curve, going back to the BIOS after switching off, after killing the service, after sleep and during a game. Then ITE chips.
   - `known: false` means that it is not known what is on the header. It may be a pump, so the limit is higher.
   - A reading makes at most one write, the same as LibreHardwareMonitor: on NCT6791D and newer it unlocks the measurement ports,
     and on the NCT668x chips we can control it turns on measurements that went out.
   - Suspected, not proven: with two NVIDIA cards, when the fans of one cannot be read for a moment, `give_back_all` may forget that it holds them (`crates/fans/src/engine.rs`).
     It takes such a card for one that was taken out. A fix changes the service, so it needs a new `VERSION`.
6. AMD, then Intel and coolers on USB. Without hardware to check them on, they have to be marked as unchecked.

Laptops usually have the manufacturer's own control and often will not work. The program should say so.
