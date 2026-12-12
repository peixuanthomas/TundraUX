# TundraUX in QEMU

This experiment runs Ubuntu Minimal 24.04 LTS on x86-64. The VM starts a single
Wayland application on its first console. Cage gives the screen and input devices
to foot, which runs TundraUX with Sixel image support. No graphical login or
desktop environment is installed. Exiting TundraUX powers off the guest.

## Start the installed VM

Double-click [start.cmd](start.cmd) on Windows with WSLg and a WSL distribution
named `Ubuntu`. On Linux, run `bash packaging/linux/qemu/run.sh`.
The disk lives at `~/.local/share/tundraux-qemu/ubuntu.qcow2` in Linux.
It grows as needed up to 8 GiB. QEMU uses KVM, two virtual CPUs, 2 GiB of RAM,
a 1280 × 800 SDL window, and an absolute pointing device.
The session checks the display width before starting foot. On smaller screens
it reduces the font size to fit the 108 columns TundraUX needs.

On a newly built disk, complete the normal setup and choose **Image** on the
third page. F9 keeps the standard Linux text icons. Subsequent boots open Home.
Click the top-left title or press Esc on Home, choose **Exit TundraUX**, and
let QEMU close before starting it again.

The local `tundra` account has no password login or sudo rights. Anyone who
starts the VM has access to that workspace. The guest uses the build host's
time zone when available. SSH server and Snap services are disabled. The
launcher shares no host folders and forwards no network ports. The bundled
fonts display Chinese text. This minimal session has no input method editor.

The program in `/opt/tundraux` belongs to root, so the session cannot update
it in place. Use a separate disk to try a new build and keep the original
disk for its files and settings.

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

Use the [Linux portable build](../../../docs/README-TECHNICAL.md#linux-packaging)
from this checkout or an existing trusted portable archive.

```sh
python3 scripts/build-vim.py --output target/release/vim
bash scripts/package-linux.sh
bash packaging/linux/qemu/build.sh dist/tundraux-*-linux-x86_64-portable.tar.gz
bash packaging/linux/qemu/run.sh
```

The builder verifies Ubuntu's signed checksums and starts a temporary VM with
a read-only setup disk. Only the guest runs `install.sh`. After the guest
shuts down, the builder checks the disk before saving it. An existing disk
is preserved. To test a separate build, set `TUNDRA_VM_DIR` to another
directory for both scripts.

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
