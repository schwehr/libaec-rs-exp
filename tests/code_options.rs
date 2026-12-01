mod common;

use common::TestState;
use libaec_rs::{
    buffer_decode, buffer_encode, Params, AEC_DATA_3BYTE, AEC_DATA_MSB, AEC_DATA_PREPROCESS,
    AEC_DATA_SIGNED, AEC_NOT_ENFORCE, AEC_RESTRICTED,
};

const BUF_SIZE: usize = 1024 * 3;

fn check_block_sizes(state: &mut TestState, small: bool, expected_id: u32, id_len: u32) {
    for bs in [8u32, 16, 32, 64] {
        state.block_size = bs;
        let max_rsi = (BUF_SIZE / (bs as usize * state.bytes_per_sample)).min(4096) as u32;
        if small {
            let mut rsis = [1u32, 2, 3, 4, 5, 7, 8, 16, 32, 64, 65, max_rsi]
                .into_iter()
                .filter(|&r| r >= 1 && r <= max_rsi)
                .collect::<Vec<_>>();
            rsis.sort_unstable();
            rsis.dedup();
            for rsi in rsis {
                state.rsi = rsi;
                state.encode_decode_small();
                let got_id = u32::from(state.cbuf[0] >> (8 - id_len));
                assert_eq!(
                    got_id, expected_id,
                    "bs={bs}, rsi={rsi}, bps={}, flags={}: got ID {got_id:#x}, expected {expected_id:#x}",
                    state.bits_per_sample, state.flags
                );
            }
        } else {
            for rsi in 1..=max_rsi {
                state.rsi = rsi;
                state.encode_decode_large();
                let got_id = u32::from(state.cbuf[0] >> (8 - id_len));
                assert_eq!(
                    got_id, expected_id,
                    "bs={bs}, rsi={rsi}, bps={}, flags={}: got ID {got_id:#x}, expected {expected_id:#x}",
                    state.bits_per_sample, state.flags
                );
            }
        }
    }
}

fn check_zero(state: &mut TestState, small: bool) {
    if (state.flags & AEC_DATA_PREPROCESS) != 0 {
        state.ubuf.fill(0x55);
    } else {
        state.ubuf.fill(0);
    }
    check_block_sizes(state, small, 0, state.id_len + 1);
}

fn check_splitting(state: &mut TestState, small: bool, k: u32) {
    let size = state.bytes_per_sample;
    let flags = state.flags;
    let xmin = state.xmin as u64;
    let pp = (flags & AEC_DATA_PREPROCESS) != 0;
    for chunk in state.ubuf.chunks_exact_mut(4 * size) {
        if pp {
            common::write_sample(
                flags,
                size,
                &mut chunk[0..size],
                xmin.wrapping_add((1u64 << (k - 1)) - 1),
            );
            common::write_sample(flags, size, &mut chunk[size..2 * size], xmin);
            common::write_sample(
                flags,
                size,
                &mut chunk[2 * size..3 * size],
                xmin.wrapping_add((1u64 << (k + 1)) - 1),
            );
            common::write_sample(flags, size, &mut chunk[3 * size..4 * size], xmin);
        } else {
            common::write_sample(flags, size, &mut chunk[0..size], 0);
            common::write_sample(flags, size, &mut chunk[size..2 * size], (1u64 << k) - 1);
            common::write_sample(flags, size, &mut chunk[2 * size..3 * size], 0);
            common::write_sample(
                flags,
                size,
                &mut chunk[3 * size..4 * size],
                (1u64 << (k + 2)) - 1,
            );
        }
    }
    check_block_sizes(state, small, k + 1, state.id_len);
}

fn check_uncompressed(state: &mut TestState, small: bool) {
    let size = state.bytes_per_sample;
    let flags = state.flags;
    let xmax = state.xmax;
    let xmin = state.xmin as u64;
    for chunk in state.ubuf.chunks_exact_mut(2 * size) {
        common::write_sample(flags, size, &mut chunk[0..size], xmax);
        common::write_sample(flags, size, &mut chunk[size..2 * size], xmin);
    }
    check_block_sizes(state, small, (1u32 << state.id_len) - 1, state.id_len);
}

fn check_fs(state: &mut TestState, small: bool) {
    let size = state.bytes_per_sample;
    let flags = state.flags;
    let xmin = state.xmin as u64;
    let pp = (flags & AEC_DATA_PREPROCESS) != 0;
    for chunk in state.ubuf.chunks_exact_mut(4 * size) {
        if pp {
            common::write_sample(flags, size, &mut chunk[0..size], xmin.wrapping_add(2));
            common::write_sample(flags, size, &mut chunk[size..2 * size], xmin);
            common::write_sample(flags, size, &mut chunk[2 * size..3 * size], xmin);
            common::write_sample(flags, size, &mut chunk[3 * size..4 * size], xmin);
        } else {
            common::write_sample(flags, size, &mut chunk[0..size], 0);
            common::write_sample(flags, size, &mut chunk[size..2 * size], 0);
            common::write_sample(flags, size, &mut chunk[2 * size..3 * size], 0);
            common::write_sample(flags, size, &mut chunk[3 * size..4 * size], 4);
        }
    }
    check_block_sizes(state, small, 1, state.id_len);
}

fn check_se(state: &mut TestState, small: bool) {
    let size = state.bytes_per_sample;
    let flags = state.flags;
    let xmax = state.xmax;
    let pp = (flags & AEC_DATA_PREPROCESS) != 0;
    for chunk in state.ubuf.chunks_exact_mut(8 * size) {
        if pp {
            for idx in 0..4 {
                common::write_sample(
                    flags,
                    size,
                    &mut chunk[idx * size..(idx + 1) * size],
                    xmax - 1,
                );
            }
            for idx in 4..8 {
                common::write_sample(flags, size, &mut chunk[idx * size..(idx + 1) * size], xmax);
            }
        } else {
            for idx in 0..4 {
                common::write_sample(flags, size, &mut chunk[idx * size..(idx + 1) * size], 0);
            }
            common::write_sample(flags, size, &mut chunk[4 * size..5 * size], 1);
            common::write_sample(flags, size, &mut chunk[5 * size..6 * size], 0);
            common::write_sample(flags, size, &mut chunk[6 * size..7 * size], 0);
            common::write_sample(flags, size, &mut chunk[7 * size..8 * size], 2);
        }
    }
    check_block_sizes(state, small, 1, state.id_len + 1);
}

fn check_bps(state: &mut TestState, small: bool) {
    for bps in [8u32, 16, 24, 32] {
        state.bits_per_sample = bps;
        if bps == 24 {
            state.flags |= AEC_DATA_3BYTE;
        } else {
            state.flags &= !AEC_DATA_3BYTE;
        }
        state.update();
        check_zero(state, small);
        check_se(state, small);
        check_uncompressed(state, small);
        check_fs(state, small);
        for k in 1..(bps - 2) {
            check_splitting(state, small, k);
        }
    }
}

fn check_byte_orderings(small: bool) {
    let mut state = TestState::new(BUF_SIZE);
    state.flags = 0;
    check_bps(&mut state, small);

    state.flags |= AEC_DATA_PREPROCESS;
    check_bps(&mut state, small);

    state.flags |= AEC_DATA_SIGNED;
    check_bps(&mut state, small);

    state.flags &= !AEC_DATA_SIGNED;
    state.flags |= AEC_DATA_MSB;
    check_bps(&mut state, small);

    state.flags |= AEC_DATA_SIGNED;
    check_bps(&mut state, small);
}

#[test]
fn check_code_options_small_buffers() {
    check_byte_orderings(true);
}

#[test]
fn check_code_options_large_buffers() {
    check_byte_orderings(false);
}

#[test]
fn check_extra_formats_and_zero_runs() {
    // 24-bit stored in 4 bytes (no AEC_DATA_3BYTE), both LSB and MSB, signed & unsigned.
    for flags in [
        AEC_DATA_PREPROCESS,
        AEC_DATA_PREPROCESS | AEC_DATA_SIGNED,
        AEC_DATA_PREPROCESS | AEC_DATA_MSB,
        AEC_DATA_PREPROCESS | AEC_DATA_SIGNED | AEC_DATA_MSB,
    ] {
        let params = Params::new(24, 16, 4, flags);
        let mut input = Vec::new();
        let mut expected = Vec::new();
        for i in 0..64u32 {
            let signed_val = ((i as i32) - 32) * 1000;
            let in_val = if (flags & AEC_DATA_SIGNED) != 0 {
                (signed_val as u32) & 0x00ff_ffff
            } else {
                i * 1000
            };
            let out_val = if (flags & AEC_DATA_SIGNED) != 0 {
                signed_val as u32
            } else {
                i * 1000
            };
            if (flags & AEC_DATA_MSB) != 0 {
                input.extend_from_slice(&in_val.to_be_bytes());
                expected.extend_from_slice(&out_val.to_be_bytes());
            } else {
                input.extend_from_slice(&in_val.to_le_bytes());
                expected.extend_from_slice(&out_val.to_le_bytes());
            }
        }
        let mut comp = vec![0u8; input.len() * 2 + 64];
        let clen = buffer_encode(params, &input, &mut comp).unwrap();
        let mut out = vec![0u8; input.len()];
        let dlen = buffer_decode(params, &comp[..clen], &mut out).unwrap();
        assert_eq!(dlen, expected.len());
        assert_eq!(out, expected);
    }

    // Zero run >= 5 interrupted by non-zero block (tests non-ROS zero run >= 5 and block_nonzero)
    // plus zero run ending at segment boundary (blocks_dispensed % 64 == 0).
    let params = Params::new(8, 8, 80, AEC_DATA_PREPROCESS);
    let mut input = vec![0u8; 80 * 8];
    // Block 6 (samples 48..56) non-zero, leaving blocks 0..5 all-zero (5 blocks before non-zero, wait:
    // preprocessed ref_sample at 0 means blocks 0..5 are 0 -> 6 zero blocks before non-zero!).
    input[50] = 7;
    // Block 64..79 are 0 -> block 63 hits blocks_dispensed % 64 == 0 with ROS!
    let mut comp = vec![0u8; input.len() * 2 + 64];
    let clen = buffer_encode(params, &input, &mut comp).unwrap();
    let mut out = vec![0u8; input.len()];
    let dlen = buffer_decode(params, &comp[..clen], &mut out).unwrap();
    assert_eq!(dlen, input.len());
    assert_eq!(out, input);

    // Non-standard block size with AEC_NOT_ENFORCE and pp (block_size = 2) and restricted 1..=4 bits.
    for (bps, flags) in [
        (1, AEC_DATA_PREPROCESS | AEC_RESTRICTED),
        (3, AEC_DATA_PREPROCESS | AEC_RESTRICTED),
        (8, AEC_DATA_PREPROCESS | AEC_NOT_ENFORCE),
    ] {
        let bs = if (flags & AEC_NOT_ENFORCE) != 0 { 2 } else { 8 };
        let params = Params::new(bps, bs, 4, flags);
        let mask = ((1u16 << bps) - 1) as u8;
        let input: Vec<u8> = (0..64u8).map(|i| (i.wrapping_mul(3)) & mask).collect();
        let mut comp = vec![0u8; 256];
        let clen = buffer_encode(params, &input, &mut comp).unwrap();
        let mut out = vec![0u8; input.len()];
        let dlen = buffer_decode(params, &comp[..clen], &mut out).unwrap();
        assert_eq!(dlen, input.len());
        assert_eq!(out, input);
    }

    // Unsigned and signed preprocess boundary cases: wrap-around extreme transitions.
    for (bps, signed) in [(8u32, false), (8u32, true), (32u32, false), (32u32, true)] {
        let flags = AEC_DATA_PREPROCESS | if signed { AEC_DATA_SIGNED } else { 0 };
        let params = Params::new(bps, 8, 2, flags);
        let mut input = Vec::new();
        let vals: &[u32] = if bps == 8 {
            if signed {
                &[
                    127, 128, 0, 127, 255, 128, 10, 200, 127, 0, 128, 255, 1, 2, 3, 4,
                ]
            } else {
                &[
                    0, 255, 10, 250, 200, 10, 255, 0, 128, 255, 0, 128, 1, 254, 2, 253,
                ]
            }
        } else if signed {
            &[
                i32::MAX as u32,
                i32::MIN as u32,
                0,
                i32::MAX as u32,
                u32::MAX,
                i32::MIN as u32,
                1000,
                -1000i32 as u32,
                i32::MAX as u32,
                0,
                i32::MIN as u32,
                u32::MAX,
                1,
                -1i32 as u32,
                2,
                -2i32 as u32,
            ]
        } else {
            &[
                0,
                u32::MAX,
                100,
                u32::MAX - 10,
                u32::MAX / 2 + 5,
                10,
                u32::MAX,
                0,
                1u32 << 31,
                u32::MAX,
                0,
                1u32 << 31,
                1,
                u32::MAX - 1,
                2,
                u32::MAX - 2,
            ]
        };
        for &v in vals {
            if bps == 8 {
                input.push(v as u8);
            } else {
                input.extend_from_slice(&v.to_le_bytes());
            }
        }
        let mut comp = vec![0u8; 256];
        let clen = buffer_encode(params, &input, &mut comp).unwrap();
        let mut out = vec![0u8; input.len()];
        let dlen = buffer_decode(params, &comp[..clen], &mut out).unwrap();
        assert_eq!(dlen, input.len());
        assert_eq!(out, input);
    }
}
