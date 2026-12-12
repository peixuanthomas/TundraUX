#!/usr/bin/env bash
set -eu

# greetd expects this session to stay open until a successful sign-in.
if [[ ! -e /etc/tundraux/owner ]]; then
  env -u GREETD_SOCK TUNDRAUX_PROVISION=1 /opt/tundraux/tundra-shell
  test -e /etc/tundraux/owner
fi
exec /opt/tundraux/tundra-shell __greeter
