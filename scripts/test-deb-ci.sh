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

check_install() {
    test "$(dpkg-query -W -f='${Status} ${Version} ${Architecture}' "$id")" = "install ok installed $1 amd64"
    test "$("$bin" --version)" = "$name $1 (deb)"
    dpkg-query -S "$bin" | grep -Fx "$id: $bin"
    desktop-file-validate "$desktop"
    grep -Fx "Exec=$bin %F" "$desktop"
    test -s "/usr/share/icons/hicolor/256x256/apps/$id.png"
}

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
echo '{}' > "$settings"
echo 'voice fixture' > "$voice"
sha256sum "$settings" "$voice" > "$home/checksums"
sudo apt-get install -y --no-install-recommends "$second"
check_install "$second_version"
sha256sum -c "$home/checksums"
sudo apt-get remove -y "$id"
test ! -e "$bin"
test ! -e "$desktop"
test ! -e "/usr/share/icons/hicolor/256x256/apps/$id.png"
sha256sum -c "$home/checksums"
