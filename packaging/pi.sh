#!/usr/bin/env bash
# Stage the upstream standalone package; never resolve Pi from a project PATH.
set -euo pipefail
version=1.10.0
destination=${1:?destination}
platform=${2:-$(uname -s | tr '[:upper:]' '[:lower:]')}
case ${3:-$(uname -m)} in
    aarch64|arm64) arch=arm64 ;;
    x86_64|amd64|x64) arch=x64 ;;
    *) exit 1 ;;
esac
name=pi-$platform-$arch.tar.gz
if [[ $platform == windows ]]; then name=pi-windows-$arch.zip; fi
case $name in
    pi-darwin-arm64.tar.gz) digest=f62b267c3f5a47b5cf2c560f883b599f530be1729e5a33b4df4769e9b32b1f8f ;;
    pi-darwin-x64.tar.gz) digest=ef00212bb6347f81c9c0ab1fde4d07ba958ffb26078e07e6c6202ab1907fe4e6 ;;
    pi-linux-arm64.tar.gz) digest=8a481b3a167f8442813e2263b1f6025a99480ac39b1d02f841b4627a8b2aaaba ;;
    pi-linux-x64.tar.gz) digest=9d3ab63c88f9974b74526b206592f50b2ef6e5858a5016d174a0234b28a6bd82 ;;
    pi-windows-arm64.zip) digest=28cd1c08118f53f643067af6f10b035cfa23138613da4356f67543400ed6f527 ;;
    pi-windows-x64.zip) digest=ebfb395df6253aebf410f1efb27c8bc763d126b525f6a6b0adef6b952e5761cb ;;
    *) echo "Unsupported Pi package $name" >&2; exit 1 ;;
esac
cache=target/pi/$version
mkdir -p "$cache" "$destination"
archive=$cache/$name
work=$(mktemp -d "$cache/stage.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
check() {
    if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | grep -q "^$digest "
}
if ! [[ -f $archive ]] || ! check "$archive"; then
    curl -fsSL --retry 4 "https://github.com/earendil-works/pi/releases/download/v$version/$name" -o "$work/download"
    check "$work/download"
    mv "$work/download" "$archive"
fi
if [[ $platform == windows ]]; then
    unzip -q "$archive" -d "$work/pi"
    test -s "$work/pi/pi.exe"
else
    tar -xzf "$archive" -C "$work"
    test -x "$work/pi/pi"
fi
cp packaging/pi-LICENSE "$work/pi/LICENSE"
rm -rf "${destination:?}/pi"
mv "$work/pi" "$destination/pi"
