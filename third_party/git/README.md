# Git for TundraUX

These archives contain the Git programs used by [git-runtime](../../crates/git-runtime/README.md). They come from [GitHub Desktop's Dugite Native v2.56.1 release](https://github.com/desktop/dugite-native/releases/tag/v2.56.1). The application only needs Git, its HTTPS transport and support for local repositories. The archive omits the credential manager, Git LFS and interactive tools. Windows includes the supporting libraries and shell from MinGit. Linux uses the host's zlib and libcurl.

## Sources and licenses

- [Git 2.56.1 source](https://github.com/git/git/tree/03b41523c576f26ad34085378717a0c1b287470f) and [Git for Windows 2.56.1.windows.1](https://github.com/git-for-windows/git/tree/v2.56.1.windows.1)
- [Dugite build scripts](https://github.com/desktop/dugite-native/tree/v2.56.1/script) and [Git for Windows packaging](https://github.com/git-for-windows/build-extra)
- [Git license and distribution details](../../crates/ascii-assets/assets/licenses/git.txt). The Windows archive also includes the library notices shipped with MinGit.

## Repack

Download the three original tarballs and run the script from the repository root. The script checks the published SHA-256 for each input, copies the selected files unchanged and writes the archives beside the script. Cargo embeds only the archive matching the target.

```sh
gh release download v2.56.1 -R desktop/dugite-native -D target/git-dist \
  -p '*-windows-x64.tar.gz' -p '*-ubuntu-x64.tar.gz' -p '*-macOS-arm64.tar.gz'
python3 third_party/git/pack.py target/git-dist
cargo test --locked -p git-runtime
```
