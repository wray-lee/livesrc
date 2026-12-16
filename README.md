# livesrc

Print playable live stream URLs from a room URL. GPL-3.0-or-later.

Workspace: `crates/livesrc-core` (library, single `extract` entry) + `crates/livesrc` (CLI binary `livesrc`).
Ticket 01 wires Twitch end to end (GQL metadata -> playback token -> usher v2 HLS master -> sorted streams).
Later tickets add the other platforms and the terminal UI (`-F`, color, spinner).

Build note (this machine): the MSVC `link.exe` is shadowed by Git Bash's `/usr/bin/link`, so builds here use the already-installed `stable-x86_64-pc-windows-gnu` toolchain (`RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu`, `CARGO_BUILD_JOBS=8`). Other machines with a working MSVC linker can use the default toolchain unchanged.

Run:

- `livesrc https://www.twitch.tv/dakotaz` prints one HLS URL (exit 0; 3 when offline).
- `livesrc https://www.twitch.tv/dakotaz --json` prints the full Extraction with `schema_version`.
