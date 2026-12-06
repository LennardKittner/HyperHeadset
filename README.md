# HyperHeadset

[![AUR Git Version](https://img.shields.io/aur/version/hyper-headset-git)](https://aur.archlinux.org/packages/hyper-headset-git)
[![AUR Bin Version](https://img.shields.io/aur/version/hyper-headset-bin)](https://aur.archlinux.org/packages/hyper-headset-bin)
[![GitHub Release](https://img.shields.io/github/v/release/LennardKittner/HyperHeadset)](https://github.com/LennardKittner/HyperHeadset/releases)
[![GitHub Downloads](https://img.shields.io/github/downloads/LennardKittner/HyperHeadset/total.svg?label=GitHub%20Downloads)](https://github.com/LennardKittner/HyperHeadset/releases)
[![Sponsor](https://img.shields.io/badge/-Sponsor-green?style=flat&logo=github)](https://github.com/sponsors/LennardKittner)

A CLI and tray application for monitoring and managing HyperX headsets.

|     OS      |                       Tooltip                        |                      Context Menu                      |
| :---------: | :--------------------------------------------------: | :----------------------------------------------------: |
|  **Linux**  |  <img src=./screenshots/tray_linux.png width="280">  |  <img src=./screenshots/tray_linux_2.png width="280">  |
|  **macOS**  |  <img src=./screenshots/tray_macOS.png width="280">  |  <img src=./screenshots/tray_macOS_2.png width="280">  |
| **Windows** | <img src=./screenshots/tray_windows.png width="280"> | <img src=./screenshots/tray_windows_2.png width="280"> |

This project is not affiliated with, endorsed by, or associated with HyperX or its parent company in any way. All trademarks and brand names belong to their respective owners.

## Compatibility

Both the CLI and tray applications are compatible with Linux, MacOS, and Windows.

**Supported Headsets**:

- HyperX Cloud II Wireless HP vendor ID
- HyperX Cloud II Wireless HyperX vendor ID
- HyperX Cloud II Core Wireless
- HyperX Cloud III Wireless
- HyperX Cloud III S Wireless (Linux may need a [USB quirk](#cloud-iii-s-wireless-usb-quirk-linux-only))
- HyperX Cloud Stinger 2 Wireless
- HyperX Cloud Flight S
- HyperX Cloud Flight Wireless
- HyperX Cloud Alpha Wireless
- [WIP] HyperX Cloud Mix 2 ([Test Branch](https://github.com/LennardKittner/HyperHeadset/tree/cloud_mix_2) [Give feedback](https://github.com/LennardKittner/HyperHeadset/issues/35))
- [WIP] HyperX Cloud Core Wireless ([Test Branch](https://github.com/LennardKittner/HyperHeadset/tree/cloud-core) [Help add support](https://github.com/LennardKittner/HyperHeadset/issues/59))

If your headset is not supported, feel free to open an issue; be sure to include the name, product ID, and vendor ID.

## Installation

### Arch Linux (AUR)

No manual setup required (dependencies and udev rules are handled automatically):

```bash
yay -S hyper-headset-git
```

or

```bash
yay -S hyper-headset-bin
```

### Prebuilt Binary (Linux/MacOS/Windows)

Download from [GitHub releases](https://github.com/LennardKittner/HyperHeadset/releases). Or install it via [crates.io](https://crates.io/crates/hyper_headset) `cargo install hyper_headset`.

⚠️**Linux Only**: The required udev rules will be installed automatically when the program is launched if they are missing.
You will be prompted to allow the installation.

If automatic installation fails, you can install them manually (see Prerequisites -> Udev below)

Set `HYPERHEADSET_NO_AUTO_UDEV` to `1` or `true` before launching to disable the automatic check.

## Build from Source

To build both applications, use:
`cargo build --release`

See prerequisites below for installing dependencies.
If the required udev rules are missing on Linux, the program will prompt you to install them automatically.

### Build with features

If your headset supports EQ (e.g. Cloud III S Wireless), add `--features eq-editor` for the full EQ experience (tray presets + TUI editor):

```sh
cargo build --release --features eq-editor
```

Use `--features eq-support` instead if you only want tray EQ presets without the TUI editor.

## Prerequisites

### Dependencies

These dependencies are probably already installed.

Debian/Ubuntu:

`sudo apt install libdbus-1-dev libusb-1.0-0-dev libudev-dev`

Arch:

`sudo pacman -S dbus libusb`

MacOS:

`brew install libusb`

GNOME:

You may have to install [AppIndicator and KStatusNotifierItem Support](https://extensions.gnome.org/extension/615/appindicator-support/) and [Status Icons ](https://extensions.gnome.org/extension/7332/status-icons/)

### Udev (Linux only)

Normally the program installs the required udev rules automatically on first launch.

If that fails, create the file: `/etc/udev/rules.d/99-HyperHeadset.rules` with the following content inside:

```
SUBSYSTEMS=="usb", ATTRS{idProduct}=="018b", ATTRS{idVendor}=="03f0", MODE="0666"
SUBSYSTEMS=="usb", ATTRS{idProduct}=="0696", ATTRS{idVendor}=="03f0", MODE="0666"
SUBSYSTEMS=="usb", ATTRS{idProduct}=="1718", ATTRS{idVendor}=="0951", MODE="0666"
SUBSYSTEMS=="usb", ATTRS{idProduct}=="0d93", ATTRS{idVendor}=="03f0", MODE="0666"
SUBSYSTEMS=="usb", ATTRS{idProduct}=="05b7", ATTRS{idVendor}=="03f0", MODE="0666"
SUBSYSTEMS=="usb", ATTRS{idProduct}=="06be", ATTRS{idVendor}=="03f0", MODE="0666"
SUBSYSTEMS=="usb", ATTRS{idProduct}=="16ea", ATTRS{idVendor}=="0951", MODE="0666"
SUBSYSTEMS=="usb", ATTRS{idProduct}=="16eb", ATTRS{idVendor}=="0951", MODE="0666"
SUBSYSTEMS=="usb", ATTRS{idProduct}=="0c9d", ATTRS{idVendor}=="03f0", MODE="0666"
SUBSYSTEMS=="usb", ATTRS{idProduct}=="098d", ATTRS{idVendor}=="03f0", MODE="0666"
SUBSYSTEMS=="usb", ATTRS{idProduct}=="1765", ATTRS{idVendor}=="03f0", MODE="0666"
SUBSYSTEMS=="usb", ATTRS{idProduct}=="1743", ATTRS{idVendor}=="03f0", MODE="0666"
SUBSYSTEMS=="usb", ATTRS{idProduct}=="069f", ATTRS{idVendor}=="03f0", MODE="0666"
SUBSYSTEMS=="usb", ATTRS{idProduct}=="0995", ATTRS{idVendor}=="03f0", MODE="0666"
SUBSYSTEMS=="usb", ATTRS{idProduct}=="02cc", ATTRS{idVendor}=="03f0", MODE="0666"
SUBSYSTEMS=="usb", ATTRS{idProduct}=="0e90", ATTRS{idVendor}=="03f0", MODE="0666"
SUBSYSTEMS=="usb", ATTRS{idProduct}=="1749", ATTRS{idVendor}=="0951", MODE="0666"
SUBSYSTEMS=="usb", ATTRS{idProduct}=="16c4", ATTRS{idVendor}=="0951", MODE="0666"
SUBSYSTEMS=="usb", ATTRS{idProduct}=="1723", ATTRS{idVendor}=="0951", MODE="0666"

KERNEL=="hidraw*", ATTRS{idProduct}=="0d93", ATTRS{idVendor}=="03f0", MODE="0666"
KERNEL=="hidraw*", ATTRS{idProduct}=="018b", ATTRS{idVendor}=="03f0", MODE="0666"
KERNEL=="hidraw*", ATTRS{idProduct}=="0696", ATTRS{idVendor}=="03f0", MODE="0666"
KERNEL=="hidraw*", ATTRS{idProduct}=="1718", ATTRS{idVendor}=="0951", MODE="0666"
KERNEL=="hidraw*", ATTRS{idProduct}=="05b7", ATTRS{idVendor}=="03f0", MODE="0666"
KERNEL=="hidraw*", ATTRS{idProduct}=="06be", ATTRS{idVendor}=="03f0", MODE="0666"
KERNEL=="hidraw*", ATTRS{idProduct}=="16ea", ATTRS{idVendor}=="0951", MODE="0666"
KERNEL=="hidraw*", ATTRS{idProduct}=="16eb", ATTRS{idVendor}=="0951", MODE="0666"
KERNEL=="hidraw*", ATTRS{idProduct}=="0c9d", ATTRS{idVendor}=="03f0", MODE="0666"
KERNEL=="hidraw*", ATTRS{idProduct}=="098d", ATTRS{idVendor}=="03f0", MODE="0666"
KERNEL=="hidraw*", ATTRS{idProduct}=="1765", ATTRS{idVendor}=="03f0", MODE="0666"
KERNEL=="hidraw*", ATTRS{idProduct}=="1743", ATTRS{idVendor}=="03f0", MODE="0666"
KERNEL=="hidraw*", ATTRS{idProduct}=="069f", ATTRS{idVendor}=="03f0", MODE="0666"
KERNEL=="hidraw*", ATTRS{idProduct}=="0995", ATTRS{idVendor}=="03f0", MODE="0666"
KERNEL=="hidraw*", ATTRS{idProduct}=="02cc", ATTRS{idVendor}=="03f0", MODE="0666"
KERNEL=="hidraw*", ATTRS{idProduct}=="0e90", ATTRS{idVendor}=="03f0", MODE="0666"
KERNEL=="hidraw*", ATTRS{idProduct}=="1749", ATTRS{idVendor}=="0951", MODE="0666"
KERNEL=="hidraw*", ATTRS{idProduct}=="16c4", ATTRS{idVendor}=="0951", MODE="0666"
KERNEL=="hidraw*", ATTRS{idProduct}=="1723", ATTRS{idVendor}=="0951", MODE="0666"
```

Once created, replug the wireless dongle or run `sudo udevadm control --reload-rules && sudo udevadm trigger`.

## Usage

```
hyper_headset_cli --help
A CLI application for monitoring and managing HyperX headsets.

Usage: hyper_headset_cli [OPTIONS]

Options:
      --automatic-shutdown <automatic-shutdown>
          Set the delay in minutes after which the headset will automatically shutdown.
          0 will disable automatic shutdown.
      --mute <mute>
          Mute or unmute the headset. [possible values: true, false]
      --enable-side-tone <enable-side-tone>
          Enable or disable side tone. [possible values: true, false]
      --side-tone-volume <side-tone-volume>
          Set the side tone volume.
      --enable-voice-prompt <enable-voice-prompt>
          Enable voice prompt. This may not be supported on your device. [possible values: true, false]
      --surround-sound <surround-sound>
          Enables surround sound. This may be on by default and cannot be changed on your device. [possible values: true, false]
      --mute-playback <mute-playback>
          Mute or unmute playback. This may not be supported on your device. [possible values: true, false]
      --activate-noise-gate <activate-noise-gate>
          Activates noise gate. [possible values: true, false]
      --eq
          Open interactive EQ editor (TUI).
          This may not be supported on your device.
      --eq-profile <BAND=DB,...>
          Set full EQ profile. Unspecified bands reset to 0 dB.
          This may not be supported on your device.
          BAND: index 0-9 or frequency (1khz, 250hz). Bare integers are indices, not Hz.
            [0=32Hz, 1=64Hz, 2=125Hz, 3=250Hz, 4=500Hz, 5=1kHz, 6=2kHz, 7=4kHz, 8=8kHz, 9=16kHz]
          DB: -12.0 to 12.0.
          Example: --eq-profile 5=-12.0,1khz=3.0,16khz=4.0
      --eq-band <BAND=DB[,...]>
          Adjust specific bands. Repeatable, comma-separated (last write wins per band).
          This may not be supported on your device.
          Others unchanged. Use alone or with --eq-profile (overrides on top of the profile).
          See --eq-profile for band/dB reference.
          Example: --eq-band 5=-12.0,1khz=3.0 --eq-band 1=-12.0
      --fix-usb-quirk
          Linux only. Apply the USB quirk the Cloud III S dongle needs to pass on replies.
          Offers to keep it across reboots with GRUB, or to uninstall it from GRUB.
          Asks before changing anything and uses sudo.
  -v, --verbose
          Use verbose output
      --json
          Use JSON output. Time is in seconds.
  -h, --help
          Print help
  -V, --version
          Print version

Help only lists commands supported by this headset.
```

`hyper_headset_cli` without any arguments will print all available headset information.

```
hyper_headset --help
A tray application for monitoring HyperX headsets.

Usage: hyper_headset [OPTIONS]

Options:
      --refresh-interval <refresh-interval>
          Set the refresh interval (in seconds) [default: 3]
      --press-mute-key <press-mute-key>
          The app will simulate pressing the microphone mute key whoever the headsets is muted or unmuted. [default: true] [possible values: true, false]
  -v, --verbose
          Use verbose output
      --monochrome-icons
          Use the symbolic (monochrome) variants of the system tray icons
      --auto-switch-audio [<auto-switch-audio>]
          Automatically switch the default audio output when the headset connects or disconnects [default: false] [possible values: true, false]
      --fallback-sink <SINK>
          Audio output sink name to switch to when the headset disconnects (defaults to the previously active sink)
  -h, --help
          Print help
  -V, --version
          Print version
```

`hyper_headset` without any arguments will start the tray application with a 3s refresh interval.
Once it's open, hover over the headset icon in the system tray or right-click to view details such as the battery level.
You can also change device properties or exit via the right-click menu.
By default, the tray app sends a MicMute key press whenever the headset is muted or unmuted.
Since there is no MicMute key on Windows and MacOS f20 is used instead.
This allows applications such as Discord to react when the hardware mute button on the headset is pressed.

To set this up, start the tray app, open Discord, and create a new keybind via **User Settings** -> **Keybinds** -> **Add a Keybind**.
For the action, select _Toggle Mute_, then click _Record Keybind_ and press the headset's mute button while recording.

Discord should now automatically mute and unmute when the headset does.
Because the action only toggles Discord's state, you may need to synchronize it once by manually muting or unmuting Discord.

## Cloud III S Wireless USB quirk (Linux only)

<details>
<summary>The app only shows <code>Connected: true</code>, with no battery level or other states</summary>

The dongle is not passing on the headset's replies.
After power-up it checks the size of the first USB configuration descriptor request: Windows asks for 255 bytes, Linux for 9, which leaves the dongle in this state until it loses power. Audio, the microphone and changing settings still work. See [#36](https://github.com/LennardKittner/HyperHeadset/issues/36#issuecomment-6097161753).

A USB quirk makes Linux ask for 255 bytes. It needs kernel 7.1.9, 7.2 or newer, or a distribution kernel with the change backported; other kernels silently ignore it.

The app warns you when it detects this. To apply the quirk, run the following (also available from the tray warning). It keeps quirks you already have, asks before using `sudo`, then asks you to replug the dongle and checks that the replies come through:

```sh
hyper_headset_cli --fix-usb-quirk
```

Or set it by hand, using your product ID from `lsusb` (`06be` or `02cc`). Note that this replaces any other USB quirks you have set:

```sh
echo 03f0:06be:r | sudo tee /sys/module/usbcore/parameters/quirks
```

Either way, then unplug the dongle, wait 5 s and plug it back in.

The setting is lost on reboot. Once `--fix-usb-quirk` has confirmed that replies come through, it offers to keep the quirk with GRUB. This is available where GRUB reads `/etc/default/grub.d` and has `update-grub`, as on Debian and Ubuntu: it writes `/etc/default/grub.d/hyper-headset-usb-quirk.cfg` and runs `update-grub`. To uninstall, run `--fix-usb-quirk` again and answer yes when asked; the running system keeps the quirk until you reboot. It changes nothing if your GRUB config already sets USB quirks. If you already applied the fix, run it again to get the offer.

Otherwise, add `usbcore.quirks=03f0:06be:r` (with your product ID) to your kernel command line; how depends on your bootloader, so see your distribution's documentation.

</details>

## Contributing / TODOs

- [ ] Add Docs
- [ ] Let CLI periodically output the state
- [ ] Waybar applet
- [x] Add to crates.io
- [x] Update ksni
- [x] Optional CLI output in JSON
- [x] Menu bar app for MacOS.
- [x] Windows support
- [x] Allow configuration via tray app
- [x] Actively configure the headset.
- [x] Query device state instead of only relying on events.

You can contribute code or monitor packets using Wireshark or dnSpy from the HyperX app on Windows.

Reverse engineering proprietary software may be restricted by its license agreement.
Ensure you comply with relevant laws and regulations.

### AI Policy

I'm writing the codebase by hand, but contributors are welcome to use AI tools when working on PRs.

However, **you are responsible for understanding and owning the code you submit**, regardless of whether it was written by you or generated with AI. 
You should be able to explain your implementation, answer questions about it, and make changes based on review feedback.

I generally discourage large, fully AI-generated PRs.
They tend to require more review, discussion, and iteration before everyone is satisfied with the result.

I'd much rather see smaller, focused PRs that are easy to understand, review, and iterate on.

### Verifying changes before submitting a PR

```sh
./preflight                 # check what's new since your last push
./preflight --base <ref>    # check against an explicit base (e.g. upstream/dev)
./preflight --remote        # additionally dispatch the real CI workflow for full 3-OS coverage
```

Run `./preflight --help` for what it checks and why, and for every option.

### How to use Wireshark to capture packets

This [guide](https://github.com/liquidctl/liquidctl/blob/main/docs/developer/capturing-usb-traffic.md) is very helpful.
In my case, the filter `usb.idVendor == 0x03f0 && usb.idProduct == 0x018b` only showed on request.
I then only listened to the port on which this request was sent, e.g., `(usb.src == "3.5.0") || (usb.dst =="3.5.0")`.
If you have an older headset, you may have to use a different vendor and product ID `usb.idVendor == 0x0951 && usb.idProduct == 0x1718`.
Once you have set the filters, you can perform various actions and review the packets transmitted to and from the headset.

## Other Projects

This project was inspired by [hyperx-cloud-flight](https://github.com/kondinskis/hyperx-cloud-flight).

## Attribution

<a href="https://www.flaticon.com/free-icons/headphones" title="headphones icons">Headphones icons created by sonnycandra - Flaticon</a>
