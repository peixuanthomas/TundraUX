#!/usr/bin/python3 -I
"""Root-only account setup and AA policy for the Ubuntu image."""
import fcntl
import grp
import json
import os
from pathlib import Path
import pwd
import re
import subprocess
import sys
import unicodedata
from zoneinfo import available_timezones


SETTINGS = Path("/etc/tundraux")
OWNER = SETTINGS / "owner"
PROVISION_RULE = Path("/etc/sudoers.d/91-tundraux-provision")
AA_RULE = Path("/etc/sudoers.d/90-tundraux-aa")
SHELL = "/opt/tundraux/tundra-shell"


def fail(reason="failed"):
    print(reason)
    raise SystemExit(1)


def run(*command, data=b"", **options):
    subprocess.run(command, input=data, stdout=subprocess.DEVNULL,
                   check=True, **options)


def publish(path, text):
    # The caller holds the setup lock. Only root can write this directory.
    temp = path.with_suffix(".new")
    with temp.open("w") as stream:
        os.fchmod(stream.fileno(), 0o440 if path == AA_RULE else 0o644)
        stream.write(text)
        stream.flush()
        os.fsync(stream.fileno())
    if path == AA_RULE:
        run("/usr/sbin/visudo", "-cf", str(temp))
    temp.replace(path)


def set_policy(uid, policy):
    if uid < 1000 or policy not in ("manual", "automatic", "deny"):
        fail()
    # The broker also checks aa-policy, so a partial write cannot grant approval.
    if policy == "automatic":
        publish(AA_RULE, f"#{uid} ALL=(root) NOPASSWD: NOSETENV: {SHELL} "
                         f"__aa-session {uid} --watchdog-owner\n")
    else:
        AA_RULE.unlink(missing_ok=True)
    publish(SETTINGS / "aa-policy", f"# {policy}\n")


def validate(request):
    name = request["username"]
    if not re.fullmatch(r"[a-z][a-z0-9_-]{0,30}", name):
        fail("invalid_username")
    password = request.pop("password")
    if (len(password) < 8 or len(password.encode()) > 256
            or any(unicodedata.category(c) == "Cc" for c in password)):
        fail("invalid_password")
    if request["timezone"] not in available_timezones():
        fail("invalid_timezone")
    if (request["language"] not in ("en-US", "zh-CN")
            or request["auto_admin"] not in ("manual", "automatic")):
        fail()
    return password


def provision(request):
    password = validate(request)
    name = request["username"]
    home = Path("/home") / name
    pending = SETTINGS / "pending"
    if pending.exists():
        # Only resume a user we created before power was interrupted.
        uid, previous = pending.read_text().split()
        user = pwd.getpwuid(int(uid))
        if user.pw_name != previous or user.pw_uid < 1000:
            fail()
        if previous != name:
            fail("username_taken")
    else:
        if (any(user.pw_name == name for user in pwd.getpwall())
                or any(group.gr_name == name for group in grp.getgrall())
                or os.path.lexists(home)):
            fail("username_taken")
        run("/usr/sbin/useradd", "-m", "-U", "-G", "sudo", "-s", "/bin/bash", name)
        user = pwd.getpwnam(name)
    try:
        publish(pending, f"{user.pw_uid} {name}\n")
        run(SHELL, "__init-profile", data=json.dumps(request).encode(),
            user=user.pw_uid, group=user.pw_gid, extra_groups=os.getgrouplist(name, user.pw_gid),
            cwd=home, env={"HOME": str(home), "USER": name, "LOGNAME": name,
                           "LANG": "C.UTF-8", "PATH": "/usr/local/bin:/usr/bin:/bin"})
        run("/usr/bin/timedatectl", "set-timezone", request["timezone"])
        publish(SETTINGS / "language", request["language"] + "\n")
        run("/usr/sbin/chpasswd", data=f"{name}:{password}\n".encode())
        set_policy(user.pw_uid, request["auto_admin"])
        publish(OWNER, f"{user.pw_uid}\n")
    except Exception:
        set_policy(user.pw_uid, "manual")
        run("/usr/sbin/userdel", "-r", name)
        pending.unlink(missing_ok=True)
        raise
    pending.unlink()
    PROVISION_RULE.unlink(missing_ok=True)


def main():
    if os.geteuid() != 0:
        fail()
    os.chdir("/")
    with open("/run/tundraux-account.lock", "w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if len(sys.argv) == 1 and os.environ.get("SUDO_USER") == "tundra" and not OWNER.exists():
            provision(json.loads(sys.stdin.buffer.read(16384)))
        elif len(sys.argv) == 3 and OWNER.read_text().strip() == sys.argv[1]:
            set_policy(int(sys.argv[1]), sys.argv[2])
        else:
            fail()


if __name__ == "__main__":
    try:
        main()
    except (KeyError, ValueError, TypeError, OSError, subprocess.CalledProcessError):
        fail()
