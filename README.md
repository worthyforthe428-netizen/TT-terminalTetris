# TT-terminalTetris
<img width="673" height="548" alt="Screenshot From 2026-12-01 04-58-44" src="https://github.com/user-attachments/assets/345d934f-a096-43c1-aec6-4b958dab72e1" />

**TT** is a classic Tetris game that runs right in your terminal, written in Rust.
It has colorful blocks, a ghost piece, hold and next-piece previews, and
gets faster as you level up.

## Features
- 🦀 **Built in Rust** so it's fast, responsive and lightweight
- 🎨 **Colorful blocks** drawn right in the terminal
- 👻 **Ghost piece** that shows where your block will land
- 🔄 **Hold & Next** so you can save a piece for later and see what's coming
- 📈 **Score, lines & levels** with speed that rises as you clear lines
- ⏸️ **Pause** whenever you need a break

## Controls
| Key       | Action                   |
|-----------|--------------------------|
| ← →       | Move left / right        |
| ↓         | Soft drop                |
| ↑ / x     | Rotate clockwise         |
| z         | Rotate counter-clockwise |
| Space     | Hard drop                |
| c         | Hold piece               |
| p         | Pause                    |
| q         | Quit                     |

## Requirements
- [Rust](https://www.rust-lang.org/tools/install) (cargo)
- Brain

## Build & Run
​```bash
git clone https://github.com/worthyforthe428-netizen/TT-terminalTetris.git
cd TT-terminalTetris
cargo run --release
​```
