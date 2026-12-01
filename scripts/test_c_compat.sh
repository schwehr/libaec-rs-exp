#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
UPSTREAM_DIR="${LIBAEC_UPSTREAM_DIR:-/usr/local/google/home/schwehr/.gemini/jetski/brain/f7a49ad3-c364-40ae-84a0-adbed683f465/scratch/libaec-upstream}"
TMP_DIR="$(mktemp -d /tmp/libaec-rs-c-compat.XXXXXX)"
trap 'rm -rf "${TMP_DIR}"' EXIT

PREFIX="${TMP_DIR}/prefix"
"${ROOT_DIR}/scripts/install_capi.sh" "${PREFIX}"

echo "=== 1. Verifying dynamic symbols and ELF SONAMEs ==="
AEC_SYMS="$(nm -D --defined-only "${PREFIX}/lib/libaec.so.0.1.8" | awk '{print $3}' | sort)"
EXPECTED_AEC_SYMS="$(printf '%s\n' \
    aec_buffer_decode \
    aec_buffer_encode \
    aec_buffer_seek \
    aec_decode \
    aec_decode_count_offsets \
    aec_decode_enable_offsets \
    aec_decode_end \
    aec_decode_get_offsets \
    aec_decode_init \
    aec_decode_range \
    aec_encode \
    aec_encode_count_offsets \
    aec_encode_enable_offsets \
    aec_encode_end \
    aec_encode_get_offsets \
    aec_encode_init | sort)"

if [[ "${AEC_SYMS}" != "${EXPECTED_AEC_SYMS}" ]]; then
    echo "ERROR: libaec.so dynamic symbols mismatch!"
    diff -u <(echo "${EXPECTED_AEC_SYMS}") <(echo "${AEC_SYMS}") || true
    exit 1
fi

SZ_SYMS="$(nm -D --defined-only "${PREFIX}/lib/libsz.so.2.0.1" | awk '{print $3}' | sort)"
EXPECTED_SZ_SYMS="$(printf '%s\n' \
    SZ_BufftoBuffCompress \
    SZ_BufftoBuffDecompress \
    SZ_Compress \
    SZ_encoder_enabled \
    ${EXPECTED_AEC_SYMS} | sort)"

if [[ "${SZ_SYMS}" != "${EXPECTED_SZ_SYMS}" ]]; then
    echo "ERROR: libsz.so dynamic symbols mismatch!"
    diff -u <(echo "${EXPECTED_SZ_SYMS}") <(echo "${SZ_SYMS}") || true
    exit 1
fi

readelf -d "${PREFIX}/lib/libaec.so.0.1.8" | grep -q 'Library soname: \[libaec\.so\.0\]'
readelf -d "${PREFIX}/lib/libsz.so.2.0.1" | grep -q 'Library soname: \[libsz\.so\.2\]'
echo "Dynamic symbols and SONAMEs verified."

echo "=== 2. Compiling & running upstream C tests (shared & static) ==="
C_BUILD="${TMP_DIR}/upstream_c_tests"
mkdir -p "${C_BUILD}"
cat > "${C_BUILD}/config.h" <<'EOF'
#define HAVE_SNPRINTF 1
EOF

UP_TESTS="${UPSTREAM_DIR}/tests"
COMMON_CFLAGS=(-std=c99 -O2 -Wall -I"${PREFIX}/include" -I"${C_BUILD}" -I"${UP_TESTS}")

gcc "${COMMON_CFLAGS[@]}" -c "${UP_TESTS}/check_aec.c" -o "${C_BUILD}/check_aec.o"

for t in check_code_options check_buffer_sizes check_seeking check_long_fs check_corrupt_input check_rsi_block_access; do
    gcc "${COMMON_CFLAGS[@]}" "${UP_TESTS}/${t}.c" "${C_BUILD}/check_aec.o" \
        -L"${PREFIX}/lib" -Wl,-rpath,"${PREFIX}/lib" -laec \
        -o "${C_BUILD}/${t}"
    echo "--- Running upstream ${t} (shared) ---"
    "${C_BUILD}/${t}"
done

for t in check_szcomp check_sz_input; do
    gcc "${COMMON_CFLAGS[@]}" "${UP_TESTS}/${t}.c" "${C_BUILD}/check_aec.o" \
        -L"${PREFIX}/lib" -Wl,-rpath,"${PREFIX}/lib" -lsz \
        -o "${C_BUILD}/${t}"
done
echo "--- Running upstream check_sz_input (shared) ---"
"${C_BUILD}/check_sz_input"
echo "--- Running upstream check_szcomp (shared) ---"
"${C_BUILD}/check_szcomp" "${ROOT_DIR}/data/121B2TestData/ExtendedParameters/sar32bit.dat"

# Also verify static linking of libaec.a and libsz.a
gcc "${COMMON_CFLAGS[@]}" "${UP_TESTS}/check_code_options.c" "${C_BUILD}/check_aec.o" \
    "${PREFIX}/lib/libaec.a" -lgcc_s -lutil -lrt -lpthread -lm -ldl \
    -o "${C_BUILD}/check_code_options_static"
echo "--- Running upstream check_code_options (static) ---"
"${C_BUILD}/check_code_options_static" >/dev/null
gcc "${COMMON_CFLAGS[@]}" "${UP_TESTS}/check_sz_input.c" "${C_BUILD}/check_aec.o" \
    "${PREFIX}/lib/libsz.a" -lgcc_s -lutil -lrt -lpthread -lm -ldl \
    -o "${C_BUILD}/check_sz_input_static"
echo "--- Running upstream check_sz_input (static) ---"
"${C_BUILD}/check_sz_input_static"
echo "Upstream C tests (shared & static) passed."

echo "=== 3. Verifying HDF5 drop-in SZIP compatibility & two-way interop ==="
HDF5_CFLAGS="$(pkg-config --cflags hdf5)"
HDF5_LIBS="$(pkg-config --libs hdf5)"
# shellcheck disable=SC2086
gcc -std=c99 -O2 -Wall "${ROOT_DIR}/c_tests/test_hdf5_szip.c" \
    ${HDF5_CFLAGS} ${HDF5_LIBS} -lm -o "${TMP_DIR}/test_hdf5_szip"

LD_LIBRARY_PATH="${PREFIX}/lib" ldd "${TMP_DIR}/test_hdf5_szip" | grep -F "${PREFIX}/lib/libsz.so.2"
LD_LIBRARY_PATH="${PREFIX}/lib" "${TMP_DIR}/test_hdf5_szip"

# Two-way HDF5 interop: Rust libsz writes -> system C libsz reads; system C writes -> Rust reads
LD_LIBRARY_PATH="${PREFIX}/lib" "${TMP_DIR}/test_hdf5_szip" --write "${TMP_DIR}/rust.h5"
"${TMP_DIR}/test_hdf5_szip" --read "${TMP_DIR}/rust.h5"
"${TMP_DIR}/test_hdf5_szip" --write "${TMP_DIR}/sys.h5"
LD_LIBRARY_PATH="${PREFIX}/lib" "${TMP_DIR}/test_hdf5_szip" --read "${TMP_DIR}/sys.h5"
echo "HDF5 SZIP compatibility & two-way interop passed."

echo "=== 4. Verifying ecCodes C++ compatibility & two-way interop ==="
g++ -std=c++17 -O2 -Wall -DLIBAEC_SHARED -I"${PREFIX}/include" \
    "${ROOT_DIR}/c_tests/test_eccodes_compat.cc" \
    -L"${PREFIX}/lib" -Wl,-rpath,"${PREFIX}/lib" -laec \
    -o "${TMP_DIR}/test_eccodes_rust"
g++ -std=c++17 -O2 -Wall -DLIBAEC_SHARED \
    "${ROOT_DIR}/c_tests/test_eccodes_compat.cc" \
    -laec -o "${TMP_DIR}/test_eccodes_sys"

ldd "${TMP_DIR}/test_eccodes_rust" | grep -F "${PREFIX}/lib/libaec.so.0"
"${TMP_DIR}/test_eccodes_rust"

mkdir -p "${TMP_DIR}/ec_rust" "${TMP_DIR}/ec_sys"
"${TMP_DIR}/test_eccodes_rust" --write "${TMP_DIR}/ec_rust"
"${TMP_DIR}/test_eccodes_sys" --read "${TMP_DIR}/ec_rust"
"${TMP_DIR}/test_eccodes_sys" --write "${TMP_DIR}/ec_sys"
"${TMP_DIR}/test_eccodes_rust" --read "${TMP_DIR}/ec_sys"
echo "ecCodes C++ compatibility & two-way interop passed."

echo "=== 5. Verifying CMake find_package(libaec 1.1.4) in shared & static modes ==="
for mode in OFF ON; do
    BUILD_CMAKE="${TMP_DIR}/cmake_${mode}"
    cmake -S "${ROOT_DIR}/c_tests/cmake_consumer" -B "${BUILD_CMAKE}" \
        -DCMAKE_PREFIX_PATH="${PREFIX}" \
        -DUSE_STATIC="${mode}"
    cmake --build "${BUILD_CMAKE}"
    if [[ "${mode}" == "OFF" ]]; then
        ldd "${BUILD_CMAKE}/consumer_aec" | grep -F "${PREFIX}/lib/libaec.so.0"
        ldd "${BUILD_CMAKE}/consumer_sz" | grep -F "${PREFIX}/lib/libsz.so.2"
    fi
    "${BUILD_CMAKE}/consumer_aec"
    "${BUILD_CMAKE}/consumer_sz"
done

echo "=== Verifying pkg-config files ==="
PKG_CONFIG_PATH="${PREFIX}/lib/pkgconfig" pkg-config --modversion libaec | grep -qx "1.1.8"
PKG_CONFIG_PATH="${PREFIX}/lib/pkgconfig" pkg-config --modversion sz | grep -qx "1.1.8"

echo "ALL C ABI COMPATIBILITY CHECKS PASSED!"
