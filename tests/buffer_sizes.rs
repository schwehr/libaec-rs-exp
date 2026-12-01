mod common;

use common::TestState;
use libaec_rs::{buffer_decode, Encoder, Flush, Params, AEC_DATA_PREPROCESS};

const BUF_SIZE: usize = 1024 * 3;

#[test]
fn check_buffer_sizes() {
    let mut state = TestState::new(BUF_SIZE);
    state.flags = AEC_DATA_PREPROCESS;
    state.bits_per_sample = 32;
    state.update();

    let size = state.bytes_per_sample;
    let flags = state.flags;
    let xmax = state.xmax;
    let xmin = state.xmin as u64;
    for chunk in state.ubuf.chunks_exact_mut(2 * size) {
        common::write_sample(flags, size, &mut chunk[0..size], xmax);
        common::write_sample(flags, size, &mut chunk[size..2 * size], xmin);
    }

    for bs in [8u32, 16, 32, 64] {
        state.block_size = bs;
        state.rsi = (BUF_SIZE / (bs as usize * size)) as u32;
        state.ibuf_len = BUF_SIZE;
        state.encode_decode_large();
    }

    for bs in [8u32, 16, 32, 64] {
        state.block_size = bs;
        state.rsi = (BUF_SIZE / (bs as usize * size)) as u32;
        state.ibuf_len = BUF_SIZE - 2 * bs as usize + 4;
        let decoded = state.encode_decode_large();
        assert_eq!(decoded, BUF_SIZE);
    }
}

#[test]
fn check_streaming_tiny_and_empty_outputs() {
    // Test empty input flush with 0-byte output then 1-byte output (FinalBytePending resumable).
    let params = Params::new(8, 8, 2, 0);
    let mut enc = Encoder::new(params).unwrap();
    let (ci, po) = enc.encode(&[], &mut [], Flush::Flush);
    assert_eq!((ci, po), (0, 0));
    let mut one = [0u8; 1];
    let (ci, po) = enc.encode(&[], &mut one, Flush::Flush);
    assert_eq!((ci, po), (0, 1));
    assert_eq!(one, [0x00]);
    // Calling encode again after Done returns (0, 0).
    assert_eq!(enc.encode(&[1, 2], &mut one, Flush::Flush), (0, 0));
    enc.finish().unwrap();

    // Test 0-byte output buffer when flushing a non-empty block queue, then draining 1 byte at a time.
    let mut enc = Encoder::new(Params::new(8, 8, 1, AEC_DATA_PREPROCESS)).unwrap();
    let input = [10u8, 20, 30, 40, 50, 60, 70, 80];
    let (ci, po) = enc.encode(&input, &mut [], Flush::NoFlush);
    assert_eq!(ci, 8);
    assert_eq!(po, 0);
    let mut compressed = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        let (_, n) = enc.encode(&[], &mut byte, Flush::Flush);
        if n == 0 {
            break;
        }
        compressed.push(byte[0]);
    }
    assert_eq!(enc.total_in(), 8);
    assert_eq!(enc.total_out(), compressed.len());
    enc.finish().unwrap();

    let mut decoded = vec![0u8; 8];
    let dlen = buffer_decode(
        Params::new(8, 8, 1, AEC_DATA_PREPROCESS),
        &compressed,
        &mut decoded,
    )
    .unwrap();
    assert_eq!(dlen, 8);
    assert_eq!(decoded, input);

    // Test streaming with partial sample input across NoFlush calls + block_nonzero queue drain.
    let params = Params::new(16, 8, 4, AEC_DATA_PREPROCESS);
    let mut enc = Encoder::new(params).unwrap();
    let mut raw = vec![0u8; 64]; // 32 samples, 4 blocks of 8
    raw[32..34].copy_from_slice(&42u16.to_le_bytes()); // block 2 non-zero after blocks 0..1 zero
    let mut out = Vec::new();
    let mut in_pos = 0usize;
    while in_pos < raw.len() {
        let mut buf = [0u8; 1];
        let end = (in_pos + 2).min(raw.len());
        let (c, p) = enc.encode(&raw[in_pos..end], &mut buf, Flush::NoFlush);
        in_pos += c;
        out.extend_from_slice(&buf[..p]);
    }
    loop {
        let mut buf = [0u8; 1];
        let (_, p) = enc.encode(&[], &mut buf, Flush::Flush);
        if p == 0 {
            break;
        }
        out.extend_from_slice(&buf[..p]);
    }
    enc.finish().unwrap();

    let mut dec_out = vec![0u8; 64];
    let n = buffer_decode(params, &out, &mut dec_out).unwrap();
    assert_eq!(n, 64);
    assert_eq!(dec_out, raw);
}
