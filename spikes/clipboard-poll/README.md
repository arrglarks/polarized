# clipboard-poll spike

Throwaway test binary for **Task: verify background clipboard polling on GNOME Wayland** (#20).
It polls `arboard` (with `wayland-data-control`, the same as the Tauri clipboard plugin) every 400 ms
from a background thread and prints each change. arboard's backend choice is logged at `warn`/`trace`.

```sh
cd spikes/clipboard-poll
cargo run --release
```

Do **not** set `GDK_BACKEND`. Leave the terminal unfocused while you copy.
