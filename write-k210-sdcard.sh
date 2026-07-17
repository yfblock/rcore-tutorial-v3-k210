#!/usr/bin/env bash

set -euo pipefail

ROOT_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
DEVICE=${1:-/dev/sda}
DEVICE=$(readlink -f -- "$DEVICE")
IMAGE="$ROOT_DIR/user/target/riscv64gc-unknown-none-elf/release/fs.img"

if [[ ! -b "$DEVICE" ]]; then
    echo "error: $DEVICE is not a block device" >&2
    exit 1
fi

if [[ $(lsblk -dn -o TYPE -- "$DEVICE" | xargs) != disk ]]; then
    echo "error: pass the whole disk, not a partition: $DEVICE" >&2
    exit 1
fi

if [[ $(lsblk -dn -o RM -- "$DEVICE" | xargs) != 1 ]]; then
    echo "error: refusing to write non-removable device $DEVICE" >&2
    exit 1
fi

ROOT_SOURCE=$(findmnt -n -o SOURCE /)
ROOT_SOURCE=${ROOT_SOURCE%%\[*}
ROOT_DISK=$(lsblk -ndo PKNAME -- "$ROOT_SOURCE" 2>/dev/null || true)
if [[ "$ROOT_SOURCE" == "$DEVICE"* || ( -n "$ROOT_DISK" && "/dev/$ROOT_DISK" == "$DEVICE" ) ]]; then
    echo "error: refusing to overwrite the system disk $DEVICE" >&2
    exit 1
fi

echo "Target device:"
lsblk -o NAME,PATH,RM,SIZE,RO,TYPE,FSTYPE,LABEL,MOUNTPOINTS,MODEL,TRAN -- "$DEVICE"
echo
echo "Building the latest user programs and easy-fs image..."
make -C "$ROOT_DIR/os" fs-img TEST=

IMAGE_SIZE=$(stat -c %s -- "$IMAGE")
DEVICE_SIZE=$(lsblk -bdn -o SIZE -- "$DEVICE" | xargs)
if (( IMAGE_SIZE > DEVICE_SIZE )); then
    echo "error: image is larger than $DEVICE" >&2
    exit 1
fi

echo
echo "WARNING: all existing data on $DEVICE will be overwritten."
read -r -p "Type '$DEVICE' to continue: " CONFIRMATION
if [[ "$CONFIRMATION" != "$DEVICE" ]]; then
    echo "Cancelled."
    exit 1
fi

sudo -v

while read -r PARTITION MOUNTPOINT; do
    if [[ -n "${MOUNTPOINT:-}" ]]; then
        echo "Unmounting $PARTITION from $MOUNTPOINT"
        sudo umount -- "$PARTITION"
    fi
done < <(lsblk -nrpo NAME,MOUNTPOINT -- "$DEVICE")

echo "Clearing the first 32 MiB of $DEVICE..."
sudo dd if=/dev/zero of="$DEVICE" bs=1M count=32 conv=fsync status=progress

echo "Writing $IMAGE..."
sudo dd if="$IMAGE" of="$DEVICE" bs=4M conv=fsync status=progress
sync

echo "Verifying the written image..."
sudo cmp -n "$IMAGE_SIZE" -- "$IMAGE" "$DEVICE"
sudo blockdev --flushbufs "$DEVICE"

echo "Write and verification completed successfully."
echo "You can now remove $DEVICE and insert the SD card into the K210."
