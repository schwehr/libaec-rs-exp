mod common;

use common::TestState;
use libaec_rs::{buffer_encode, AecError, Decoder, Flush, Params, AEC_DATA_PREPROCESS};

const BUF_SIZE: usize = 1024 * 3;

fn shift_cdata(dst: &mut [u8], src: &[u8], byte_offset: usize, bit_offset: usize) {
    dst.fill(0);
    for (i, &b) in src.iter().enumerate() {
        dst[byte_offset + i] |= b >> bit_offset;
        if bit_offset > 0 {
            dst[byte_offset + i + 1] |= b << (8 - bit_offset);
        }
    }
}

#[test]
fn check_seeking() {
    let mut state = TestState::new(BUF_SIZE);
    state.flags = AEC_DATA_PREPROCESS;
    state.bits_per_sample = 32;
    state.update();

    let size = state.bytes_per_sample;
    let flags = state.flags;
    let xmax = state.xmax;
    let xmin = state.xmin as u64;
    for (idx, chunk) in state.ubuf.chunks_exact_mut(2 * size).enumerate() {
        let byte_idx = (idx * 2 * size) as u64;
        common::write_sample(flags, size, &mut chunk[0..size], xmax - (byte_idx % 64));
        common::write_sample(flags, size, &mut chunk[size..2 * size], xmin);
    }

    let mut unshifted = vec![0u8; state.cbuf.len()];
    for bs in [8u32, 16, 32, 64] {
        state.block_size = bs;
        state.rsi = (BUF_SIZE / (bs as usize * size)) as u32;
        let clen = buffer_encode(state.params(), &state.ubuf, &mut unshifted).unwrap();

        for byte_offset in 0..256usize {
            for bit_offset in 0..8usize {
                shift_cdata(&mut state.cbuf, &unshifted[..clen], byte_offset, bit_offset);
                let mut dec = Decoder::new(state.params()).unwrap();
                let in_slice = &state.cbuf[..byte_offset + clen + 1];
                let skip = dec.seek(in_slice, byte_offset * 8 + bit_offset).unwrap();
                let outcome = dec.decode(&in_slice[skip..], &mut state.obuf, Flush::Flush);
                assert_eq!(outcome.status, Ok(()));
                assert_eq!(state.ubuf, state.obuf);
            }
        }
    }
}

#[test]
fn check_seek_bounds() {
    let mut dec = Decoder::new(Params::new(8, 8, 1, 0)).unwrap();
    assert_eq!(dec.seek(&[1, 2], 24), Err(AecError::MemError));
    assert_eq!(dec.seek(&[1, 2], 17), Err(AecError::MemError));
    assert_eq!(dec.seek(&[1, 2], 16), Ok(2));
}
