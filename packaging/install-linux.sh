#!/usr/bin/env bash
# Install this unpacked bundle for the current user. Projects live outside it.
set -euo pipefail
src=$(cd -- "$(dirname -- "$0")" && pwd -P)
data=${XDG_DATA_HOME:-"$HOME/.local/share"}
base=$HOME/.local/opt/solverforge-studio
apps=$data/applications
icons=$data/icons/hicolor/256x256/apps
id=ai.solverforge.studio
case "$base" in
    /*) ;;
    *) echo 'HOME must be absolute' >&2; exit 1 ;;
esac
mkdir -p "$base"
exec 9>"$base/.install.lock"
flock -n 9 || { echo 'Another installation is running' >&2; exit 1; }
activate() {
    ln -s -- "$1" "$base/.next-$$"
    mv -Tf "$base/.next-$$" "$base/$2"
}
old=$(readlink "$base/current" || true)
usage() { echo 'Usage: install.sh [install [--routing ROUTE_TRIAL HGS]|rollback]' >&2; exit 2; }
case ${1:-install} in
    rollback)
        (( $# == 1 )) || usage
        last=$(readlink "$base/previous" || true)
        [[ $last == build.* && $last != */* && -x $base/$last/bin/studio ]] || { echo 'No previous installation' >&2; exit 1; }
        activate "$last" current
        if [[ -n $old ]]; then activate "$old" previous; fi
        exit 0 ;;
    install)
        if (( $# > 1 )); then
            [[ $# == 4 && $2 == --routing ]] || usage
            for worker in "$3" "$4"; do
                [[ -f $worker && -x $worker ]] || { echo "Missing executable: $worker" >&2; exit 1; }
            done
        fi ;;
    *) usage ;;
esac
mkdir -p "$apps" "$icons"
build=$(mktemp -d "$base/build.XXXXXXXX")
entry=$(mktemp "$apps/.$id.XXXXXXXX")
trap 'rm -f -- "$entry" "$base/.next-$$"; if [[ $(readlink "$base/current" || true) != "${build##*/}" ]]; then rm -rf -- "$build"; fi' EXIT
cp -a -- "$src/bin" "$src/share" "$src/licenses" "$src/install.sh" "$build/"
for exe in studio studio-service studio-dispatch solverforge-workbench; do
    test -x "$build/bin/$exe"
done
test -s "$build/share/solverforge-studio/workbench/Cargo.toml"
if (( $# == 4 )); then
    install -m 0755 -- "$3" "$build/bin/route-trial"
    install -m 0755 -- "$4" "$build/bin/hgs"
    (cd "$build/bin" && sha256sum route-trial hgs studio-dispatch) >"$build/routing.sha256"
    (cd "$build/bin" && sha256sum --strict -c ../routing.sha256)
fi
# Desktop Entry Exec has two escaping layers, plus percent field codes.
exe=$base/current/bin/studio
exe=${exe//\\/\\\\\\\\}
exe=${exe//\"/\\\\\"}
exe=${exe//\$/\\\\\$}
exe=${exe//\`/\\\\\`}
exe=${exe//%/%%}
[[ $exe != *$'\n'* && $exe != *$'\r'* ]]
printf '%s\n' '[Desktop Entry]' 'Type=Application' 'Name=SolverForge Studio' \
    "Exec=\"$exe\"" "Icon=$id" 'Terminal=false' 'Categories=Science;Math;' >"$entry"
chmod 0644 "$entry"
install -m 0644 "$build/share/$id.png" "$icons/$id.png"
if [[ -n $old ]]; then activate "$old" previous; fi
activate "${build##*/}" current
mv -Tf "$entry" "$apps/$id.desktop"
printf 'Installed SolverForge Studio: %s/current/bin/studio\n' "$base"
