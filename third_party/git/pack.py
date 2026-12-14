"""Repack verified GitHub Desktop Git distributions without installers or credential tools."""

import gzip
import hashlib
from pathlib import Path
import sys
import tarfile

HERE = Path(__file__).resolve().parent
PREFIX = "dugite-native-v2.56.1-238326e-"
ARCHIVES = {
    "windows-x64": "e9fa2c78952aa2c2154c26dbd4999f93269896e9fc902fa9fe840412d4ffdb04",
    "ubuntu-x64": "e5bc3e8e80b57a5bcd8da18d59b23f5b39533d19019ac1d50b0bd34f051d111d",
    "macOS-arm64": "a882ec6882416b57d212a22bac845ae27944f96cf73453a864f6a12c17863a79",
}
WINDOWS = """
git.exe git-upload-pack.exe git-remote-https.exe
libbrotlicommon.dll libbrotlidec.dll libcurl-4.dll libiconv-2.dll
libidn2-0.dll libintl-8.dll libpcre2-8-0.dll libpsl-5.dll
libssh2-1.dll libunistring-5.dll libzstd.dll zlib1.dll
""".split()


def repack(source, target):
    if hashlib.sha256(source.read_bytes()).hexdigest() != ARCHIVES[target]:
        raise ValueError(f"Unexpected SHA-256 for {source}")
    with tarfile.open(source) as dist, (HERE / f"{target}.tar.gz").open("wb") as output, \
            gzip.GzipFile(filename="", fileobj=output, mode="wb", mtime=0) as gz, \
            tarfile.open(fileobj=gz, mode="w|") as archive:
        def add(name, dest=None):
            member = dist.getmember("./" + name)
            if not member.isfile():
                raise ValueError(name)
            entry = tarfile.TarInfo(dest or name)
            entry.size = member.size
            entry.mode = 0o755 if member.mode & 0o111 else 0o644
            archive.addfile(entry, dist.extractfile(member))

        if target == "windows-x64":
            for name in WINDOWS:
                add("ucrt64/bin/" + name)
            add("usr/bin/sh.exe")
            add("usr/bin/msys-2.0.dll")
            add("LICENSE.txt")
            for member in dist:
                if member.isfile() and member.name.startswith("./ucrt64/share/licenses/"):
                    add(member.name[2:])
        else:
            add("bin/git")
            add("libexec/git-core/git-remote-http", "bin/git-remote-https")
            link = tarfile.TarInfo("bin/git-upload-pack")
            link.type = tarfile.LNKTYPE
            link.linkname = "bin/git"
            archive.addfile(link)


if __name__ == "__main__":
    for platform in ARCHIVES:
        repack(Path(sys.argv[1]) / f"{PREFIX}{platform}.tar.gz", platform)
