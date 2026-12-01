# libaec-rs

A complete Rust rewrite of [DKRZ libaec](https://gitlab.dkrz.de/dkrz-sw/libaec) (`1.1.8`), implementing Adaptive Entropy Coding (extended Golomb-Rice coding per CCSDS 121.0-B-3) and providing a drop-in C ABI (`libaec` + `libsz` SZIP compatibility) for HDF5 and ECMWF ecCodes.

## Features

- **Pure Safe Rust Core** (`#![forbid(unsafe_code)]` in `libaec-rs`):
  - Streaming and buffer encoders/decoders (`Encoder`, `Decoder`, `buffer_encode`, `buffer_decode`)
  - 1 to 32-bit signed/unsigned integer samples, LSB/MSB byte ordering, 24-bit 3-byte mode, restricted code options, RSI byte padding (`AEC_PAD_RSI`), and non-standard block sizes (`AEC_NOT_ENFORCE`)
  - RSI bit-offset capture, seeking (`Decoder::seek`), and random-access range decoding (`Decoder::decode_range`)
  - SZIP compatibility (`sz_compress`, `sz_decompress`, `sz_encoder_enabled`)
  - `graec` CLI frontend matching upstream `aec`/`graec`
- **Drop-In C & CMake Replacement** (`crates/aec-capi`, `crates/sz-capi`, `include/libaec.h`, `include/szlib.h`):
  - Shared (`libaec.so.0.1.8` with SONAME `libaec.so.0`, `libsz.so.2.0.1` with SONAME `libsz.so.2`) and static (`libaec.a`, `libsz.a`) libraries
  - Drop-in `SZ_BufftoBuffCompress`, `SZ_BufftoBuffDecompress`, `SZ_encoder_enabled`, and `SZ_Compress` for HDF5's SZIP filter (`H5Zszip.c`)
  - Drop-in `aec_*` API and `LIBAEC_DLL_EXPORTED` / `AEC_VERSION_*` header compatibility for ECMWF ecCodes (`DataCcsdsPacking.cc`)
  - CMake package configuration (`find_package(libaec CONFIG)`) supporting `libaec::aec`, `libaec::sz`, `shared`/`static` components, `libaec_USE_STATIC_LIBS`, and `SZIP_*` variables, plus `pkg-config` `.pc` files

## Building & Running Tests

```bash
cargo build --workspace
cargo test --workspace
```

### Code Coverage

Requires `llvm-profdata-22` and `llvm-cov-22`:

```bash
./scripts/coverage.sh
```

## Installing the Drop-In C API

Install headers, shared/static libraries, `graec`, CMake config files, and pkg-config files to a prefix (defaults to `./dist`):

```bash
./scripts/install_capi.sh /path/to/prefix
```

### Using with HDF5

Point `LD_LIBRARY_PATH` (or configure HDF5 with `SZIP_ROOT` / `CMAKE_PREFIX_PATH`) to the installed prefix:

```bash
LD_LIBRARY_PATH=/path/to/prefix/lib ./your_hdf5_program
```

### Using with ECMWF ecCodes

Configure ecCodes with CMake pointing at the installed prefix:

```bash
cmake -B build -DCMAKE_PREFIX_PATH=/path/to/prefix ...
```

### Running the Full C Compatibility Suite

Verifies dynamic symbol exports, ELF SONAMEs, upstream `libaec` C tests (shared & static), HDF5 SZIP filter & two-way interop, ecCodes C++ usage & two-way interop, and CMake `find_package(libaec 1.1.4)` in both shared and static modes:

```bash
./scripts/test_c_compat.sh
```

## `graec` CLI Usage

```text
graec [OPTION]... SOURCE DEST
  -3         24 bit samples are stored in 3 bytes
  -N         disable pre/post processing
  -b size    internal buffer size in samples
  -d         decode SOURCE (default: encode)
  -j samples block size in samples
  -m         samples are MSB first (default: LSB)
  -n bits    bits per sample
  -p         pad RSI to byte boundary
  -r blocks  reference sample interval in blocks
  -s         samples are signed (default: unsigned)
  -t         use restricted set of code options
```

## License

BSD-2-Clause. See [LICENSE.txt](LICENSE.txt).
