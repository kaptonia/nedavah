#!/bin/sh
# Install or upgrade a rehearsal site beside the live one: its own user, program, pages, secrets, data
# and port. It touches nothing of the live site. Run as root from a checkout:
#
#   sh deploy/rehearsal/install.sh path/to/nedavah <commit> [2]
#
# Two stand side by side, each for a line of rehearsal that runs at the same time as the other:
# campaign.nedavah.xyz (8791) and campaign2.nedavah.xyz (8792). The configuration is written once and
# then left alone.
set -eu
umask 022
BIN=${1:?the program} COMMIT=${2:?the commit it was built from} N=${3:-}
[ -f "$BIN" ] && [ "$(id -u)" -eq 0 ]
case "$N" in '') PORT=8791 ;; 2) PORT=8792 ;; *) echo "which one: nothing or 2" >&2; exit 1 ;; esac
HERE=$(cd "$(dirname "$0")" && pwd) NAME=nedavah-campaign$N; S=/usr/local/share/$NAME
random() { od -An -N32 -tx1 /dev/urandom | tr -d ' \n'; }
# The files are written for the first; the other is the same under its own name.
own() { sed -e "s/nedavah-campaign/$NAME/g" -e "s/127\.0\.0\.1:8791/127.0.0.1:$PORT/" -e "s#//campaign\.#//campaign$N.#" -e "s#//zikaron-campaign\.#//zikaron-campaign$N.#" -e "s#//eravon-campaign\.#//eravon-campaign$N.#" "$1"; }
id $NAME >/dev/null 2>&1 || useradd --system --home-dir /var/lib/$NAME --shell /usr/sbin/nologin $NAME
install -d -m 0750 -o root -g $NAME /etc/$NAME
install -d -m 0700 -o $NAME -g $NAME /var/lib/$NAME
install -d -m 0755 $S $S/zikaron $S/eravon
if [ ! -f /etc/$NAME/config.toml ]; then
  (umask 077; own "$HERE/config.toml" | sed -e "s/^secret = .*/secret = \"$(random)\"/" -e "s/^token = .*/token = \"$(random)\"/" > /etc/$NAME/config.toml)
  chown root:$NAME /etc/$NAME/config.toml; chmod 0640 /etc/$NAME/config.toml
fi
install -m 0755 "$BIN" $S/nedavah.new; mv $S/nedavah.new $S/nedavah
rm -rf $S/web.new; cp -R "$HERE/../../web" $S/web.new; chown -R root:root $S/web.new; chmod -R u=rwX,go=rX $S/web.new
rm -rf $S/web; mv $S/web.new $S/web; echo "$COMMIT" > $S/commit
install -m 0755 "$HERE/nedavah-campaign" /usr/local/bin/$NAME
own "$HERE/nedavah-campaign.service" > /etc/systemd/system/$NAME.service; chmod 0644 /etc/systemd/system/$NAME.service
systemctl daemon-reload; systemctl enable -q $NAME; systemctl restart $NAME
echo "$NAME at $COMMIT"
