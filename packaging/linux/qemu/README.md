# TundraUX on Ubuntu in VirtualBox and QEMU

This experiment runs Ubuntu Minimal 24.04 LTS on x86-64. The VM starts a single
Wayland application on its first console. Cage runs setup and sign-in. Sway
runs the signed-in desktop with no panel or desktop shortcuts of its own.
Both use foot to run TundraUX with Sixel image support. The login service
is greetd. Ubuntu checks the account password and starts the desktop with
that user's home directory and permissions.

## First boot and daily use

1. Choose a language and system time zone. Choose a theme and icons. Supported
   displays start with image icons selected. F9 keeps the default appearance.
2. Enter a Linux username and type a password twice. Use at least eight
   characters. Manual approval is the default. Create the account.
3. At sign-in, type the password and press Enter. The first user is a local
   Ubuntu administrator. Sign-in also accepts other Linux users you create.

The first account starts with File Explorer, Launcher, Command Line, Settings
and Editor on Home. Open Launcher for the other applications.

In **Settings → Display**, choose a resolution and refresh rate together.
The list starts on the current mode of the first active virtual screen.
Press F5 to refresh it. Select a row and choose **Apply**, or press Enter.
The change takes effect immediately. On small screens, the desktop scales
down until the next sign-in, when foot adjusts the font to the new width.

The session reads `$XDG_CONFIG_HOME/TundraUX/display-mode` (normally
`~/.config/TundraUX/display-mode`) before starting foot. If the saved output
or mode is unavailable, the desktop keeps the compositor's startup mode.
The sign-in screen ignores personal display preferences.

The Display page requires the Sway session shipped with this image. Ubuntu
24.04's Cage exits when applying an output configuration. Updating only the
Shell on an older Cage image leaves the page hidden.

Click the top-left title or press Esc on Home to open the power menu.
**Sign out** returns to the password prompt. **Reload desktop** restarts
TundraUX in your session. Use **Shut down computer** or **Restart computer**
to stop or restart Ubuntu. The sign-in screen can also power off the VM.

The locked system account `tundra` runs setup and the sign-in screen only.
Its one-time permission to create the owner is removed after setup. With
**Settings → System → AutoAdmin**, the owner can choose a password for
each privileged action, automatic approval for built-in AA operations, or
Deny. Changing that setting requires the password. Regular terminal sudo
uses Ubuntu's normal rules. The login password is never stored in TundraUX.

**Settings → Update** checks for [compatible Ubuntu system packages](../../../crates/app/docs/update.md#ubuntu-system-image).
AA installs the verified update for the next boot. User files stay in
`/home`. Use Packages for Ubuntu software. A portable or source build
cannot replace the VM desktop through this update page.

## Start the installed VM

Double-click [start.cmd](start.cmd) on Windows with WSLg and a WSL distribution
named `Ubuntu`. On Linux, run `bash packaging/linux/qemu/run.sh`.
The disk lives at `~/.local/share/tundraux-qemu/ubuntu.qcow2` in Linux.
It grows as needed up to 8 GiB. QEMU uses KVM, two virtual CPUs, 2 GiB of RAM,
a 1280 × 800 SDL window, and an absolute pointing device.
The session checks the display width before starting foot. On smaller screens
it reduces the font size to fit the 108 columns TundraUX needs.

The initial time zone follows the build host when available. SSH server
and Snap services are disabled. The
launcher shares no host folders and forwards no network ports. The bundled
fonts display Chinese text. This minimal session has no input method editor.

## Build a fresh disk

Use an x86-64 Ubuntu host with a writable `/dev/kvm`. For WSL, build inside
the Linux filesystem. Run the following from the repository root.

```sh
sudo apt-get update
sudo apt-get install --no-install-recommends qemu-system-x86 qemu-system-gui \
    qemu-utils genisoimage ubuntu-cloudimage-keyring curl
test -w /dev/kvm
```

If the device exists but the permission check fails, add your user with
`sudo usermod -aG kvm "$USER"` and start a new login session.

Use a clean checkout of this branch and the
[Linux build prerequisites](../../../docs/README-TECHNICAL.md#linux-packaging).
The builder checks the system marker and the Shell's compatibility report.

```sh
python3 scripts/build-vim.py --output target/release/vim
bash scripts/package-linux.sh --ubuntu-system
bash packaging/linux/qemu/build.sh dist/tundraux-*-ubuntu-system-x86_64.tar.gz
bash packaging/linux/qemu/run.sh
```

The builder verifies Ubuntu's signed checksums and starts a temporary VM with
a read-only setup disk and a serial console. This VM runs `install.sh` without
a virtual GPU. After the guest shuts down, the builder checks the disk
before saving it. An existing disk is preserved. To test a separate build,
set `TUNDRA_VM_DIR` to another directory for both scripts.

## Use a fresh disk in another VM

Export the newly built disk before starting it so the next VM gets its own
machine ID, workspace and settings. The boot image includes SATA drivers.
Wired adapters can use DHCP even if the VM changes their name or MAC address.
Booting offline also works.

Run these commands in a new output directory with the VM powered off.

```sh
disk=${TUNDRA_VM_DIR:-$HOME/.local/share/tundraux-qemu}/ubuntu.qcow2
qemu-img convert -f qcow2 -O raw "$disk" TundraUX.img
qemu-img compare -f qcow2 -F raw "$disk" TundraUX.img
```

Use the 8 GiB IMG as an existing system disk. Give each VM a separate writable
copy. In QEMU, use VirtIO graphics as in [run.sh](run.sh). The legacy
`vmware-svga` device in QEMU 8.2 cannot start this Wayland session.

For VirtualBox, convert the IMG to an independent disk on the host.

```sh
VBoxManage convertfromraw TundraUX.img TundraUX.vdi --format=VDI --variant=Standard
```

Create an Ubuntu 24.04 (64-bit) VM with EFI, two CPUs, 2 GiB of memory, a USB
tablet and VMSVGA graphics with 128 MiB of video memory and 3D disabled.
Attach the VDI to SATA port 0 and boot from the hard disk. No ISO is needed.
