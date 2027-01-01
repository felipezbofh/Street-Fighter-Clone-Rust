# Street Fighter — Native Rust Arcade Edition

A standalone native Rust implementation of the original Street Fighter arcade game built without a 68000/Z80 emulator and without loading any external ROM files at build or runtime. All 4 hardware graphics layers (`BG`, `FG`, `Sprites`, `TX`), hardware color palettes, 12 fighters, 10 tournament stages, bonus stages, 68 Oki MSM5205 ADPCM voice/impact clips, and 8-channel YM2151 FM music & sound effects are compiled natively into standalone Rust modules.

## Key Features

- **Zero External ROM Dependency** — Runs 100% standalone from native compiled Rust modules (`sf1.zip` and `roms/` are not read or used at build or runtime).
- **Starts in Free Play** — Defaults to `FREE PLAY` (`[F3]` toggles between `FREE PLAY` and `1 COIN 1 CREDIT`).
- **CRT Scanlines Defaulted OFF** — Crisp nearest-neighbor arcade presentation with CRT lines OFF by default (`[V]` toggles optional scanlines).
- **Clean Title Screen** — Year, company name, and copyright notice removed from the title screen and replaced with **`STREET FIGHTER`**.
- **USB & Bluetooth Xbox and PS5 DualSense Controller Support** — Native 6-button Capcom fighting layout (`LP / MP / HP` + `LK / MK / HK`) via Apple `GameController.framework` + `IOKit` (`IOHIDManager`) USB HID fallback on macOS (plus Windows XInput/HID and Linux evdev), supporting 1-Player and 2-Player controllers with hot-plug and Auto / PS5 / Xbox / Generic profiles.
- **Hardware GPU Offload** — Apple Metal (`MTLCreateSystemDefaultDevice`) & GLSL shader presentation (`src/gpu.rs`) with automatic CPU fallback.

## Architecture

- [`src/assets.rs`](src/assets.rs), [`src/assets_bg.rs`](src/assets_bg.rs), [`src/assets_fg.rs`](src/assets_fg.rs), [`src/assets_spr.rs`](src/assets_spr.rs) — Native 384×224 hardware palettes, 2048×16 background & foreground scrolling tilemaps, 8×8 HUD/font & title logo tiles, and all 12 fighters' full sprite sheets (`Ryu`, `Ken`, `Retsu`, `Geki`, `Joe`, `Mike`, `Lee`, `Gen`, `Birdie`, `Eagle`, `Adon`, `Sagat`), projectiles, bonus stacks, and hit sparks.
- [`src/audio.rs`](src/audio.rs), [`src/assets_audio.rs`](src/assets_audio.rs) — Dual Oki MSM5205 8 kHz ADPCM voice & impact channel decoder (`Hadouken`, `Shoryuken`, `Tatsumaki`, `Round`, `Fight!`, country callouts, KOs, hits) mixed with an 8-channel YM2151 FM synthesizer & bytecode sequencer (`44,100` Hz).
- [`src/audio_macos.rs`](src/audio_macos.rs) — Low-latency CoreAudio (`AudioQueue`) streaming ring-buffer output.
- [`src/controller.rs`](src/controller.rs) — USB & Bluetooth **PS5 DualSense**, **Xbox Series/One**, and **Generic** 6-button controller subsystem (`ControllerManager`).
- [`src/game.rs`](src/game.rs) — Complete Street Fighter game state machine (`Attract`, `CountrySelect`, `VsIntro`, `RoundIntro`, `Fighting`, `RoundOver`, `BonusStage`, `ContinuePrompt`, `VictoryEnding`, `NameEntry`, `GameOver`), 6-button attacks, special move motion detector, projectile physics, AI opponents, and 384×224 RGBA 4-layer renderer.
- [`src/gpu.rs`](src/gpu.rs) — Hardware GPU compute & presentation offload (`GpuAccelerator`).
- [`src/main.rs`](src/main.rs) — Native `macroquad` arcade window, status & live 6-button controller inspector side panel (`[Tab]`), and audio/video loop.

## Controls

### USB / Bluetooth Game Controllers (PS5 DualSense & Xbox)

| Action | PS5 DualSense | Xbox Series / One | Generic Pad |
| :--- | :--- | :--- | :--- |
| **8-Way Move / Jump / Crouch** | D-Pad or Left Stick | D-Pad or Left Stick | D-Pad or Left Stick |
| **Light / Med / Heavy Punch** | `Square` / `Triangle` / `R1` | `X` / `Y` / `RB` | `West` / `North` / `R1` |
| **Light / Med / Heavy Kick** | `Cross` / `Circle` / `R2` | `A` / `B` / `RT` | `South` / `East` / `R2` |
| **1P Start / Confirm** | `Options` | `Menu` | `Start` |
| **2P Start / Challenger Join** | `Touchpad` | `Share` | `Touchpad` / `Share` |
| **Insert Coin** | `Create` | `View` | `Select` |
| **Status Panel / Cycle Profile** | `L1` or `PS` / `R3` | `LB` or `Guide` / `R3` | `L1` or `Home` / `R3` |

### Keyboard

| Action | Player 1 | Player 2 |
| :--- | :--- | :--- |
| **Move / Jump / Crouch** | `W/A/S/D` or `Arrow Keys` | `Numpad 8/4/5/6` or `T/F/G/H` |
| **Light / Med / Heavy Punch** | `U` / `I` / `O` (or `Z` / `X` / `Space`) | `Numpad 7` / `9` / `-` (or `R` / `Y` / `RShift`) |
| **Light / Med / Heavy Kick** | `J` / `K` / `L` (or `C` / `B` / `N`) | `Numpad 1` / `2` / `3` |
| **Start (`1P` / `2P Versus`)** | `1` or `Enter` | `2` |
| **Insert Coin** | `5` | `6` |

- **Special Moves (`Ryu` & `Ken`)**:
  - **Hadouken (Fireball)**: `Down, Down-Forward, Forward + Punch`
  - **Shoryuken (Dragon Punch)**: `Forward, Down, Down-Forward + Punch`
  - **Tatsumaki Senpukyaku (Hurricane Kick)**: `Down, Down-Back, Back + Kick`
- **System Keys**: `[Tab]` Controller & GPU Panel · `[F5]` Cycle Controller Profile · `[F3]` Free Play / Coin Mode · `[V]` CRT Scanlines · `[M]` Mute · `[P]` Pause (`.` Frame Step) · `[F1]` Hide Footer · `[Backspace]` Reset.

## Build, Run & Test

```bash
# Run in release mode
cargo run --release

# Run the test suite
cargo test --offline
```
