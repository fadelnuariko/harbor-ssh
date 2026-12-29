#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
[[ $EUID == 0 && $(uname -s) == Linux ]] || { printf 'Run on Ubuntu with sudo.\n'; exit 1; }
case $(uname -m) in x86_64|aarch64) bin="sync-server-$(uname -m)" ;; *) exit 2 ;; esac
sha256sum --check SHA256SUMS
for cmd in systemctl openssl curl;do command -v "$cmd" >/dev/null;done
if ! id harbor-accounts >/dev/null 2>&1;then
 useradd --system --user-group --no-create-home --home-dir /var/lib/harbor-accounts --shell /usr/sbin/nologin harbor-accounts
fi
install -d -m 700 /etc/harbor-accounts
config=/etc/harbor-accounts/secrets.env
if [[ ! -e $config ]];then
 umask 077
 jwt=$(openssl rand -hex 32); setup=$(openssl rand -hex 32)
 printf 'HARBOR_JWT=%s\nHARBOR_SETUP=%s\n' "$jwt" "$setup" >"$config"
fi
install -m 755 "$bin" /usr/local/bin/harbor-accounts.new
mv -f /usr/local/bin/harbor-accounts.new /usr/local/bin/harbor-accounts
install -m 644 harbor-accounts.service /etc/systemd/system/harbor-accounts.service
systemctl daemon-reload
systemctl enable harbor-accounts
systemctl restart harbor-accounts
curl --retry 6 --retry-delay 1 --retry-connrefused -fsS http://127.0.0.1:8787/api/status
printf '\nLocal service ready. Configure HTTPS separately; see README.md.\n'
