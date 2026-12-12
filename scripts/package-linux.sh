#!/usr/bin/env bash
set -euo pipefail

# The original Linux archive name is reserved for clients that check both executables.
repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"

if [[ "$(uname -s)" != "Linux" || "$(uname -m)" != "x86_64" ]]; then
  echo "Linux packaging currently supports only an x86_64 Linux build host" >&2
  exit 1
fi

if [[ $# -gt 1 || ( $# -eq 1 && "$1" != "--tar-only" && "$1" != "--ubuntu-system" ) ]]; then
  echo "Usage: $0 [--tar-only|--ubuntu-system]" >&2
  exit 2
fi

version="${TUNDRAUX_VERSION:-$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n 1)}"
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "Expected a numeric major.minor.patch package version: $version" >&2
  exit 1
fi

out_dir="${TUNDRAUX_DIST_DIR:-$repo_root/dist}"
mkdir -p "$out_dir"
out_dir="$(cd "$out_dir" && pwd -P)"
if [[ "$out_dir" == "/" || "$out_dir" == "$repo_root" ]]; then
  echo "Refusing unsafe distribution directory: $out_dir" >&2
  exit 1
fi
release_dir="${CARGO_TARGET_DIR:-$repo_root/target}/release"
portable_name="tundraux-${version}-linux-x86_64"
stage_root="$out_dir/.stage"

rm -rf "$stage_root"
mkdir -p "$stage_root/$portable_name"

# Use the same package selection as the protocol 3 source updater.
cargo build --release --locked -p shell -p cli

vim_dir="${TUNDRAUX_VIM_DIR:-$release_dir/vim}"
if [[ ! -x "$vim_dir/vim" ]]; then
  echo "Build bundled Vim first: python3 scripts/build-vim.py --output '$vim_dir'" >&2
  exit 1
fi
python3 scripts/build-vim.py --output "$vim_dir" --verify-only

install -Dm755 "$release_dir/tundra-shell" "$stage_root/$portable_name/tundra-shell"
install -Dm755 packaging/linux/install-tux.sh "$stage_root/$portable_name/install-tux.sh"
cp -a "$vim_dir" "$stage_root/$portable_name/vim"
cp -a crates/ascii-assets/assets "$stage_root/$portable_name/assets"
for locale in en-US zh-CN; do
  test -s "$stage_root/$portable_name/assets/locales/$locale/manifest.toml"
done
install -Dm644 LICENSE "$stage_root/$portable_name/LICENSE"
install -Dm644 crates/weathr/LICENSE.weathr "$stage_root/$portable_name/LICENSE.weathr"
install -Dm644 third_party/opencode/LICENSE "$stage_root/$portable_name/LICENSE.opencode"
install -Dm644 docs/packaging/linux/README-LINUX.txt "$stage_root/$portable_name/README-LINUX.txt"
# The updater requires this marker beside the portable shell.
install -Dm644 packaging/linux/tundra-installation.json "$stage_root/$portable_name/tundra-installation.json"

tar -C "$stage_root" -czf "$out_dir/$portable_name-portable.tar.gz" "$portable_name"

# Protocol 3 extracts only Shell, CLI and Vim. The helper implements update commands only.
install -Dm755 "$release_dir/tundra-cli" "$stage_root/$portable_name/tundra-cli"
tar -C "$stage_root" -czf "$out_dir/$portable_name.tar.gz" \
  "$portable_name/tundra-shell" "$portable_name/tundra-cli" "$portable_name/vim" \
  "$portable_name/LICENSE" "$portable_name/LICENSE.weathr" "$portable_name/LICENSE.opencode"

artifacts=("$portable_name-portable.tar.gz" "$portable_name.tar.gz")
if [[ ${1:-} == --ubuntu-system ]]; then
  probe=$("$release_dir/tundra-shell" __update-probe)
  grep -Fqx 'ubuntu-system=1' <<<"$probe"
  grep -Fqx "version=$version" <<<"$probe"
  grep -Eq '^commit=[0-9a-f]{40}$' <<<"$probe"
  system_archive="tundraux-$version-ubuntu-system-x86_64.tar.gz"
  printf '%s\n' '{"format":1,"kind":"ubuntu-system"}' > "$stage_root/$portable_name/tundra-installation.json"
  tar -C "$stage_root" -czf "$out_dir/$system_archive" \
    "$portable_name/tundra-shell" "$portable_name/vim" "$portable_name/assets" \
    "$portable_name/tundra-installation.json" "$portable_name/LICENSE" \
    "$portable_name/LICENSE.weathr" "$portable_name/LICENSE.opencode"
  artifacts+=("$system_archive")
fi
(
  cd "$out_dir"
  sha256sum "${artifacts[@]}" > SHA256SUMS
)
rm -rf "$stage_root"
echo "Created ${artifacts[*]} in $out_dir"
