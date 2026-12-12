#!/usr/bin/env bash
set -euo pipefail
prefix=$PWD/target/highs
mkdir -p "$prefix/src"
curl --retry 4 -fsSL https://codeload.github.com/ERGO-Code/HiGHS/tar.gz/refs/tags/v1.12.0 -o "$prefix/source.tgz"
if command -v sha256sum >/dev/null; then hash=sha256sum; else hash='shasum -a 256'; fi
$hash "$prefix/source.tgz" | grep '^cd0daddaca57e66b55524588d715dc62dcee06b5ab9ad186412dc23bc71ae342 '
tar -xzf "$prefix/source.tgz" --strip-components=1 -C "$prefix/src"
cmake -S "$prefix/src" -B "$prefix/build" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$prefix" -DCMAKE_INSTALL_LIBDIR=lib -DBUILD_TESTING=OFF -DBUILD_SHARED_LIBS=ON -DHIGHSINT64=OFF -DBUILD_EXAMPLES=OFF -DZLIB=OFF -DCMAKE_INTERPROCEDURAL_OPTIMIZATION=OFF
cmake --build "$prefix/build" --config Release --target install --parallel 3
