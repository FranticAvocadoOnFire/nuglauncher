# nuglauncher

A dark, sidebar-style app launcher for Hyprland, written in Rust with GTK4 and `gtk4-layer-shell`.

- **Search** with fuzzy matching (name, generic name and keywords), live clock
- **Favorites** row (pin up to 5 apps) and a scrollable **All Apps** grid
- **Sidebar** with avatar, live CPU / RAM meters, GPU, OS and kernel, plus lock / logout / reboot / shutdown buttons (the last three ask for a second click)
- Runs as a layer-shell overlay: click outside the panel, or press `Esc`, to close. Run `nuglauncher` a second time while it's open to toggle it closed, so a single keybind opens and closes it.

## Build

Dependencies: Rust, GTK 4.8+, and `gtk4-layer-shell`.

```sh
# Arch
sudo pacman -S rust gtk4 gtk4-layer-shell
# Fedora
sudo dnf install cargo gtk4-devel gtk4-layer-shell-devel
# Debian / Ubuntu (gtk4-layer-shell isn't packaged on every release; build it from
# https://github.com/wmww/gtk4-layer-shell if apt can't find it)
sudo apt install cargo libgtk-4-dev pkg-config

cargo build --release
install -Dm755 target/release/nuglauncher ~/.local/bin/nuglauncher
```

## Hyprland setup

--Key Bindings
hl.bind("SUPER + A", hl.dsp.exec_cmd("nuglauncher"), {
		description = "Application launcher",
	})


The panel is translucent, so you'll want Hyprland to blur what's behind it. The layer's
namespace is `nuglauncher`. With the Lua config (Hyprland 0.55+):

```lua
hl.layer_rule({
  match = { namespace = "nuglauncher" },
  blur = true,
  ignore_alpha = 0.3,
})
```

On older hyprlang configs the equivalents are the `blur` and `ignorealpha` layer rules matched on
the namespace `nuglauncher`. The exact line syntax changed between releases, so check the
[layer rules page](https://wiki.hypr.land/configuring/core/rules/layer-rules/) for your version.

## Usage

| Key | Action |
| --- | --- |
| type | filter apps |
| `Enter` | launch the selected app |
| `↑` `↓` | move selection by row (`Ctrl+P` / `Ctrl+N` also work) |
| `←` `→` | move selection (only while the search box is empty) |
| `Tab` / `Shift+Tab` | next / previous app |
| `Alt+1` … `Alt+9` | launch favorite by slot |
| `Ctrl+D` or right-click | pin / unpin the selected app |
| `Esc` or click outside | close |

## Configuration

Everything is optional. `~/.config/nuglauncher/config.toml`:

```toml
terminal = "nuggetty"     # used for apps with Terminal=true, run as `<terminal> -e <cmd>`
columns = 5               # 3 to 8; applies to both the favorites row and the grid
width = 940
height = 580
time_format = "%H:%M"     # strftime
date_format = "%a, %b %e"
lock_cmd = "hyprlock"     # set any of these to "" to hide the button
logout_cmd = "hyprctl dispatch exit"
reboot_cmd = "systemctl reboot"
shutdown_cmd = "systemctl poweroff"
```

Favorites are stored in `~/.local/share/nuglauncher/favorites` (one desktop-file id per line).
On first run it pre-fills one browser, terminal, file manager, editor and media app if it finds them.

The sidebar avatar uses `~/.face` if it exists, otherwise your initial.

## Theming

The default theme is embedded from `style.css`. Put overrides in `~/.config/nuglauncher/style.css`;
they are loaded on top of the defaults. For example, to change the accent color:

```css
.wordmark { color: #ff7ac6; }
flowboxchild.app-tile:selected { border-color: #ff7ac6; background: rgba(255, 122, 198, 0.18); }
```

App icons come from your GTK icon theme (set it with `nwg-look` or `gsettings`).

## Notes

- Apps are read from the standard `.desktop` files through GIO, including Flatpak and Snap exports.
- GPU detection uses `lspci` (from `pciutils`) and shows "Unknown" if it isn't installed.
