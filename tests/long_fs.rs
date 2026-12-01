mod common;

use common::TestState;
use libaec_rs::{buffer_decode, buffer_encode, Params, AEC_DATA_PREPROCESS};

const BUF_SIZE: usize = 64 * 4;

#[test]
fn check_long_fs() {
    let mut state = TestState::new(BUF_SIZE);
    state.flags = AEC_DATA_PREPROCESS;
    state.bits_per_sample = 16;
    state.block_size = 64;
    state.rsi = 1;
    state.update();

    let size = state.bytes_per_sample;
    let bs = state.block_size as usize;
    let flags = state.flags;
    let xmin = state.xmin as u64;
    for i in 0..(bs / 2) {
        common::write_sample(flags, size, &mut state.ubuf[size * i..size * (i + 1)], xmin);
        common::write_sample(
            flags,
            size,
            &mut state.ubuf[bs * size / 2 + size * i..bs * size / 2 + size * (i + 1)],
            65000,
        );
    }

    state.encode_decode_large();
}

#[test]
fn check_direct_get_fs_multi_7byte_spans() {
    // Construct a split k=0 block with 14-bit+ FS (> 56 zero bits) inside fast-path BUFFERSPACE.
    let params = Params::new(16, 8, 1, 0);
    let mut input = vec![0u8; 16];
    // Sample 0 = 200 -> fs = 200 (spans 25 bytes of zeros -> multiple 7-byte loads in direct_get_fs),
    // Sample 1..7 = 0.
    input[0..2].copy_from_slice(&200u16.to_le_bytes());
    let mut comp = vec![0u8; 512];
    let clen = buffer_encode(params, &input, &mut comp).unwrap();
    // Pad trailing compressed bytes so fast-path BUFFERSPACE holds for the whole block.
    comp.resize(clen + 64, 0);
    let mut out = vec![0u8; 64];
    let n = buffer_decode(params, &comp, &mut out).unwrap();
    assert!(n >= 16);
    assert_eq!(&out[..16], &input[..]);
}
