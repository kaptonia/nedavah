#!/bin/sh
# Install or upgrade the site on a systemd Linux host. Run as root from a checkout:
#
#   sh deploy/site/install.sh target/release/nedavah
#
# The first time it makes the nedavah user, /etc/nedavah (the configuration from
# config.example.toml with a new secret, and a backup key), /var/lib/nedavah (all that the site
# keeps) and a daily backup in /var/backups/nedavah. Look over /etc/nedavah/config.toml, then
# `systemctl enable --now nedavah`. After that it replaces the program and the pages, and restarts;
# the configuration is left alone, and a backup is taken first.
set -eu
umask 022
BIN=${1:?the program}; [ -f "$BIN" ]; [ "$(id -u)" -eq 0 ]
HERE=$(cd "$(dirname "$0")" && pwd); TOP=$(cd "$HERE/../.." && pwd); [ -f "$TOP/web/index.html" ]
id nedavah >/dev/null 2>&1 || useradd --system --home-dir /var/lib/nedavah --shell /usr/sbin/nologin nedavah
install -d -m 0750 -o root -g nedavah /etc/nedavah
install -d -m 0700 -o nedavah -g nedavah /var/lib/nedavah
random() { od -An -N32 -tx1 /dev/urandom | tr -d ' \n'; }
[ -f /etc/nedavah/backup.key ] || (umask 077; random > /etc/nedavah/backup.key)
if [ ! -f /etc/nedavah/config.toml ]; then
  (umask 077; sed -e "s/^secret = .*/secret = \"$(random)\"/" -e 's|^data = .*|data = "/var/lib/nedavah"|' -e 's|^web = .*|web = "/usr/local/share/nedavah/web"|' "$TOP/config.example.toml" > /etc/nedavah/config.toml)
  chown root:nedavah /etc/nedavah/config.toml; chmod 0640 /etc/nedavah/config.toml; echo "wrote /etc/nedavah/config.toml: origin, admins and guild are yours to fill in"
fi
install -m 0755 "$HERE/nedavah-backup" /usr/local/bin/nedavah-backup
for u in nedavah.service nedavah-backup.service nedavah-backup.timer; do install -m 0644 "$HERE/$u" /etc/systemd/system/$u; done
systemctl daemon-reload; systemctl enable -q --now nedavah-backup.timer
if [ -f /var/lib/nedavah/nedavah.db ]; then /usr/local/bin/nedavah-backup; fi
install -m 0755 "$BIN" /usr/local/bin/nedavah.new; mv /usr/local/bin/nedavah.new /usr/local/bin/nedavah
S=/usr/local/share/nedavah; mkdir -p "$S"; rm -rf "$S/web.new" "$S/web.old"; cp -R "$TOP/web" "$S/web.new"
chown -R root:root "$S/web.new"; chmod -R u=rwX,go=rX "$S/web.new"
if [ -d "$S/web" ]; then mv "$S/web" "$S/web.old"; fi; mv "$S/web.new" "$S/web"; rm -rf "$S/web.old"
if systemctl is-active -q nedavah; then systemctl restart nedavah; echo "restarted"; else echo "ready: systemctl enable --now nedavah"; fi
