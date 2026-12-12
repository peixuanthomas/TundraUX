import io
import json
import os
import pwd
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import account


def request(**overrides):
    return dict({
        "username": "first-user",
        "password": "test-only:password",
        "timezone": "Asia/Shanghai",
        "language": "zh-CN",
        "auto_admin": "automatic",
        "appearance": {},
    }, **overrides)


class AccountTest(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.enterContext(patch.multiple(account, SETTINGS=root, OWNER=root / "owner",
                                         PROVISION_RULE=root / "provision", AA_RULE=root / "aa-rule"))
        account.PROVISION_RULE.touch()
        self.commands = self.enterContext(patch.object(account, "run"))
        self.user = pwd.struct_passwd(("first-user", "x", 1000, 1000, "", "/home/first-user", "/bin/bash"))
        self.enterContext(patch.object(pwd, "getpwnam", return_value=self.user))
        self.enterContext(patch.object(os, "getgrouplist", return_value=[1000, 27]))

    def test_invalid_input_never_reaches_a_system_command(self):
        for key, value, code in [
            ("username", "-s", "invalid_username"),
            ("username", "../home", "invalid_username"),
            ("username", "root", "username_taken"),
            ("password", "short", "invalid_password"),
            ("password", "12345678\nroot:another", "invalid_password"),
            ("password", "界" * 86, "invalid_password"),
            ("timezone", "../passwd", "invalid_timezone"),
            ("auto_admin", "anything", "failed"),
        ]:
            with self.subTest(key=key), patch("sys.stdout", new_callable=io.StringIO) as stdout:
                with self.assertRaises(SystemExit):
                    account.provision(request(**{key: value}))
                self.assertEqual(stdout.getvalue().strip(), code)
        self.commands.assert_not_called()

    def test_profile_runs_as_the_new_user_and_only_chpasswd_receives_the_password(self):
        account.provision(request())
        secret = request()["password"]
        for call in self.commands.call_args_list:
            self.assertNotIn(secret, str(call.args))
            if call.args[0] == "/usr/sbin/chpasswd":
                self.assertEqual(call.kwargs["data"], f"first-user:{secret}\n".encode())
            else:
                self.assertNotIn(secret, str(call.kwargs))
        init = self.commands.call_args_list[1]
        self.assertEqual(init.kwargs["user"], self.user.pw_uid)
        self.assertNotIn("password", json.loads(init.kwargs["data"]))
        self.commands.assert_any_call("/usr/bin/timedatectl", "set-timezone", "Asia/Shanghai")
        self.assertEqual(account.OWNER.read_text(), "1000\n")
        self.assertFalse(account.PROVISION_RULE.exists())
        self.assertFalse((account.SETTINGS / "pending").exists())
        policy = account.SETTINGS / "aa-policy"
        self.assertEqual(policy.read_text(), "# automatic\n")
        self.assertEqual(account.AA_RULE.stat().st_mode & 0o777, 0o440)
        self.assertEqual(account.AA_RULE.read_text().splitlines(), [
            "#1000 ALL=(root) NOPASSWD: NOSETENV: /opt/tundraux/tundra-shell __aa-session 1000 --watchdog-owner",
        ])
        for mode in ("manual", "deny"):
            account.set_policy(1000, mode)
            self.assertFalse(account.AA_RULE.exists())
            self.assertEqual(policy.read_text(), f"# {mode}\n")

    def test_profile_failure_keeps_setup_available_and_removes_only_the_new_user(self):
        def fail_profile(*args, **kwargs):
            if args[0] == account.SHELL:
                raise OSError("profile failed")

        self.commands.side_effect = fail_profile
        with self.assertRaises(OSError):
            account.provision(request())
        self.commands.assert_called_with("/usr/sbin/userdel", "-r", "first-user")
        self.assertFalse(account.OWNER.exists())
        self.assertTrue(account.PROVISION_RULE.exists())

    def test_interrupted_account_creation_resumes_without_creating_another_user(self):
        (account.SETTINGS / "pending").write_text("1000 first-user\n")
        with patch.object(pwd, "getpwuid", return_value=self.user):
            account.provision(request(auto_admin="manual"))
        self.assertEqual(self.commands.call_args_list[0].args, (account.SHELL, "__init-profile"))
        self.assertEqual(account.OWNER.read_text(), "1000\n")


if __name__ == "__main__":
    unittest.main()
