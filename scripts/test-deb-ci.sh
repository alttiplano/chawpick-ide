#!/usr/bin/env bash
set -euo pipefail

# Only run on the disposable GitHub-hosted Ubuntu runner.
[[ ${GITHUB_ACTIONS:-} == true && ${DEB_RUNNER:-} == github-hosted ]] || exit 1
source scripts/linux-package.sh
first="$target/deb/$id-$version-linux-x86_64.deb"
second_version="${version%.*}.$((${version##*.} + 1))"
second="$target/deb/$id-$second_version-linux-x86_64.deb"
desktop="/usr/share/applications/$id.desktop"
bin="/usr/bin/$id"
test -f "$first" && test -f "$second" || exit 1

# Build a separate verifier with a disposable public key. Neither DEB trusts it.
fixture=$(mktemp -d)
trap 'rm -rf "$fixture"' EXIT
cp -r Cargo.toml Cargo.lock apps crates assets "$fixture/"
python3 -B scripts/rehearse_linux.py "$fixture/release" "$second" "$second_version"
TEST_RELEASE_DIR="$fixture/release" TEST_REPLACEMENT_VERSION="$second_version" \
    cargo test --locked --offline -p app-update --features deb-helper \
        deb::helper::tests::packaged_deb -- --ignored --exact
request="$fixture/release/request"
test -s "$request"
python3 -B - "$fixture" <<'PYTHON'
import sys
from pathlib import Path

sys.path.insert(0, "scripts")
import release_assets as release

root = Path(sys.argv[1])
public = (root / "release/public.der").read_bytes()
lib = root / "crates/update/src/lib.rs"
source = lib.read_text()
marker = "static TRUSTED_KEYS: &[[u8; 32]] = &[];"
release.require(source.count(marker) == 1, "Review rehearsal key isolation")
lib.write_text(source.replace(marker, f"static TRUSTED_KEYS: &[[u8; 32]] = &[{list(public[-32:])}];"))
PYTHON
cargo build --locked --offline --manifest-path "$fixture/Cargo.toml" --target-dir "$fixture/target" \
    --release -p app-update --features deb-helper --bin chawpick-deb
helper="/usr/lib/$id/chawpick-deb"
rehearsal="$fixture/target/release/chawpick-deb"

check_install() {
    test "$(dpkg-query -W -f='${Status} ${Version} ${Architecture}' "$id")" = "install ok installed $1 amd64"
    test "$("$bin" --version)" = "$name $1 (deb)"
    dpkg-query -S "$bin" | grep -Fx "$id: $bin"
    test -x "$helper"
    dpkg-query -S "$helper" | grep -Fx "$id: $helper"
    desktop-file-validate "$desktop"
    grep -Fx "Exec=$bin %F" "$desktop"
    test -s "/usr/share/icons/hicolor/256x256/apps/$id.png"
}

repo=$PWD
cd "$RUNNER_TEMP"
sudo apt-get install -y --no-install-recommends "$first"
check_install "$version"
home=$(mktemp -d)
HOME="$home" xvfb-run -a bash -eu -c '
    gio launch "$1"
    window=$(timeout 45 xdotool search --sync --onlyvisible --name "$2" | head -1)
    pid=$(xdotool getwindowpid "$window")
    test "$(readlink "/proc/$pid/exe")" = "$3"
    kill "$pid"
' bash "$desktop" "$name" "$bin"

settings="$home/.config/$id/settings.json"
voice="$home/.local/share/$id/voices/fixture"
mkdir -p "$(dirname "$settings")" "$(dirname "$voice")"
echo '{"format":1,"language":"es","theme":"dark","animation_paused":true}' > "$settings"
echo 'voice fixture' > "$voice"
sha256sum "$settings" "$voice" > "$home/checksums"
expect_rejection() {
    local status=0
    sudo -n "$1" < "$2" || status=$?
    test "$status" = 10
    check_install "$version"
}
expect_rejection "$helper" "$request"
head -c -1 "$request" > "$fixture/truncated"
expect_rejection "$rehearsal" "$fixture/truncated"
# Change a byte without changing the signed length.
python3 - "$request" "$fixture/changed" <<'PYTHON'
import sys
from pathlib import Path

data = bytearray(Path(sys.argv[1]).read_bytes())
data[-1] ^= 1
Path(sys.argv[2]).write_bytes(data)
PYTHON
expect_rejection "$rehearsal" "$fixture/changed"
# Hold the same advisory lock as a competing package manager only on this runner.
sudo -n python3 -I - "$rehearsal" "$request" <<'PYTHON'
import fcntl
import subprocess
import sys

with open("/var/lib/dpkg/lock-frontend", "r+b") as lock, open(sys.argv[2], "rb") as request:
    fcntl.lockf(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    result = subprocess.run([sys.argv[1]], stdin=request, timeout=30)
    if result.returncode != 11:
        raise SystemExit(f"Expected the package-busy result, got {result.returncode}")
PYTHON
check_install "$version"
sha256sum -c "$home/checksums"
sudo -n "$rehearsal" < "$request"
check_install "$second_version"
# Run the old client against the newly installed desktop build under Xvfb.
TEST_DEB_HOME="$home" TEST_DEB_VERSION="$second_version" XDG_STATE_HOME="$home/.local/state" \
    xvfb-run -a cargo test --locked --offline --manifest-path "$repo/Cargo.toml" -p app-update \
        restart::tests::installed_deb_confirms_startup -- --ignored --exact
sha256sum -c "$home/checksums"
sudo apt-get remove -y "$id"
test ! -e "$bin"
test ! -e "$helper"
test ! -e "$desktop"
test ! -e "/usr/share/icons/hicolor/256x256/apps/$id.png"
sha256sum -c "$home/checksums"

source /etc/os-release
{
    echo "### DEB rehearsal on $PRETTY_NAME ($(uname -m))"
    echo "$version → $second_version verified with the Rust client, APT and a second launch under Xvfb."
    echo "Untrusted, truncated and altered requests were rejected. The lock test kept the original installation."
    echo "The settings and voice fixtures survived. Interactive Polkit and live sessions still need desktop checks."
} >> "$GITHUB_STEP_SUMMARY"
