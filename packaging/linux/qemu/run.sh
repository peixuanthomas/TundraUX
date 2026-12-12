#!/usr/bin/env bash
set -euo pipefail

cd "${TUNDRA_VM_DIR:-$HOME/.local/share/tundraux-qemu}"
if (( $# == 0 )); then
  set -- -display sdl,gl=off
fi

# The serial-only builder can trigger a virtio-gpu shutdown warning with no display.
if [[ ${TUNDRA_VM_BUILDER:-0} != 1 ]]; then
  set -- -device virtio-gpu-pci,xres=1280,yres=800 -device virtio-tablet-pci "$@"
fi

# A VGA text console can leave the guest at 720x400, below TundraUX's minimum.
exec qemu-system-x86_64 \
  -name TundraUX -machine q35,accel=kvm -cpu host -smp 2 -m 2048 \
  -drive file=ubuntu.qcow2,if=virtio,format=qcow2 \
  -nic user,model=virtio-net-pci \
  -vga none \
  -monitor none "$@"
