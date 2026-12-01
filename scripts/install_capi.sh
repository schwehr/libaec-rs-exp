#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PREFIX="${1:-${ROOT_DIR}/dist}"

mkdir -p "${PREFIX}/include" \
         "${PREFIX}/lib/cmake/libaec" \
         "${PREFIX}/lib/pkgconfig" \
         "${PREFIX}/bin"

cargo build --release --manifest-path "${ROOT_DIR}/Cargo.toml" --workspace

RELEASE_DIR="${ROOT_DIR}/target/release"

cp "${ROOT_DIR}/include/libaec.h" "${PREFIX}/include/libaec.h"
cp "${ROOT_DIR}/include/szlib.h" "${PREFIX}/include/szlib.h"
cp "${RELEASE_DIR}/graec" "${PREFIX}/bin/graec"

cp "${RELEASE_DIR}/libaec.so" "${PREFIX}/lib/libaec.so.0.1.8"
ln -sf "libaec.so.0.1.8" "${PREFIX}/lib/libaec.so.0"
ln -sf "libaec.so.0" "${PREFIX}/lib/libaec.so"
cp "${RELEASE_DIR}/libaec.a" "${PREFIX}/lib/libaec.a"

cp "${RELEASE_DIR}/libsz.so" "${PREFIX}/lib/libsz.so.2.0.1"
ln -sf "libsz.so.2.0.1" "${PREFIX}/lib/libsz.so.2"
ln -sf "libsz.so.2" "${PREFIX}/lib/libsz.so"
cp "${RELEASE_DIR}/libsz.a" "${PREFIX}/lib/libsz.a"

cp "${ROOT_DIR}/cmake/libaec-config.cmake" "${PREFIX}/lib/cmake/libaec/libaec-config.cmake"
cp "${ROOT_DIR}/cmake/libaec-config-version.cmake" "${PREFIX}/lib/cmake/libaec/libaec-config-version.cmake"
cp "${ROOT_DIR}/cmake/libaec_shared-targets.cmake" "${PREFIX}/lib/cmake/libaec/libaec_shared-targets.cmake"
cp "${ROOT_DIR}/cmake/libaec_static-targets.cmake" "${PREFIX}/lib/cmake/libaec/libaec_static-targets.cmake"

ABS_PREFIX="$(cd "${PREFIX}" && pwd)"
sed "s|@PREFIX@|${ABS_PREFIX}|g" "${ROOT_DIR}/cmake/libaec.pc.in" > "${PREFIX}/lib/pkgconfig/libaec.pc"
sed "s|@PREFIX@|${ABS_PREFIX}|g" "${ROOT_DIR}/cmake/sz.pc.in" > "${PREFIX}/lib/pkgconfig/sz.pc"

echo "Installed libaec-rs C ABI and headers to ${ABS_PREFIX}"
