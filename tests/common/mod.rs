#![allow(dead_code)]

use std::path::PathBuf;

use libaec_rs::{
    buffer_decode, buffer_encode, Decoder, Encoder, Flush, Params, AEC_DATA_3BYTE, AEC_DATA_MSB,
    AEC_DATA_PREPROCESS, AEC_DATA_SIGNED,
};

pub fn test_data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("data")
        .join("121B2TestData")
}

pub fn out_lsb(dest: &mut [u8], val: u64, size: usize) {
    for (i, byte) in dest.iter_mut().take(size).enumerate() {
        *byte = (val >> (8 * i)) as u8;
    }
}

pub fn out_msb(dest: &mut [u8], val: u64, size: usize) {
    for (i, byte) in dest.iter_mut().take(size).enumerate() {
        *byte = (val >> (8 * (size - 1 - i))) as u8;
    }
}

pub fn write_sample(flags: u32, bytes_per_sample: usize, dest: &mut [u8], val: u64) {
    if (flags & AEC_DATA_MSB) != 0 {
        out_msb(dest, val, bytes_per_sample);
    } else {
        out_lsb(dest, val, bytes_per_sample);
    }
}

pub struct TestState {
    pub bits_per_sample: u32,
    pub block_size: u32,
    pub rsi: u32,
    pub flags: u32,
    pub id_len: u32,
    pub bytes_per_sample: usize,
    pub ubuf: Vec<u8>,
    pub cbuf: Vec<u8>,
    pub obuf: Vec<u8>,
    pub ibuf_len: usize,
    pub xmax: u64,
    pub xmin: i64,
}

impl TestState {
    pub fn new(buf_len: usize) -> Self {
        Self {
            bits_per_sample: 8,
            block_size: 8,
            rsi: 1,
            flags: 0,
            id_len: 3,
            bytes_per_sample: 1,
            ubuf: vec![0u8; buf_len],
            cbuf: vec![0u8; 3 * buf_len],
            obuf: vec![0u8; buf_len],
            ibuf_len: buf_len,
            xmax: 0,
            xmin: 0,
        }
    }

    pub fn params(&self) -> Params {
        Params::new(self.bits_per_sample, self.block_size, self.rsi, self.flags)
    }

    pub fn update(&mut self) {
        if self.bits_per_sample > 16 {
            self.id_len = 5;
            if self.bits_per_sample <= 24 && (self.flags & AEC_DATA_3BYTE) != 0 {
                self.bytes_per_sample = 3;
            } else {
                self.bytes_per_sample = 4;
            }
        } else if self.bits_per_sample > 8 {
            self.id_len = 4;
            self.bytes_per_sample = 2;
        } else {
            self.id_len = 3;
            self.bytes_per_sample = 1;
        }

        if (self.flags & AEC_DATA_SIGNED) != 0 {
            self.xmin = -(1i64 << (self.bits_per_sample - 1));
            self.xmax = (1u64 << (self.bits_per_sample - 1)) - 1;
        } else {
            self.xmin = 0;
            self.xmax = (1u64 << self.bits_per_sample) - 1;
        }
    }

    pub fn encode_decode_small(&mut self) -> usize {
        let mut enc = Encoder::new(self.params()).expect("Encoder::new failed");

        let mut in_pos = 0usize;
        let mut out_pos = 0usize;
        let bps_bytes = self.bytes_per_sample;
        let mut avail_in = true;
        let mut avail_out = true;

        while (avail_in || avail_out) && out_pos < self.cbuf.len() {
            let in_end = if avail_in {
                let end = (in_pos + bps_bytes).min(self.ibuf_len);
                if end == in_pos {
                    avail_in = false;
                }
                end
            } else {
                in_pos
            };

            let out_end = (out_pos + 1).min(self.cbuf.len());
            let (consumed, produced) = enc.encode(
                &self.ubuf[in_pos..in_end],
                &mut self.cbuf[out_pos..out_end],
                Flush::NoFlush,
            );
            in_pos += consumed;
            if in_pos >= self.ibuf_len {
                avail_in = false;
            }
            if produced > 0 {
                out_pos += produced;
                avail_out = true;
            } else {
                avail_out = false;
            }
        }

        loop {
            let out_end = (out_pos + 1).min(self.cbuf.len());
            let (_, produced) = enc.encode(
                &self.ubuf[in_pos..self.ibuf_len],
                &mut self.cbuf[out_pos..out_end],
                Flush::Flush,
            );
            out_pos += produced;
            if produced == 0 || out_pos >= self.cbuf.len() {
                break;
            }
        }
        enc.finish().expect("enc.finish failed");
        let compressed_size = out_pos;

        let mut dec = Decoder::new(self.params()).expect("Decoder::new failed");
        let mut dec_in = 0usize;
        let mut dec_out = 0usize;
        let mut dec_avail_in = true;
        let mut dec_avail_out = true;

        while (dec_avail_in || dec_avail_out) && dec_out < self.obuf.len() {
            let in_end = if dec_avail_in {
                let end = (dec_in + 1).min(compressed_size);
                if end == dec_in {
                    dec_avail_in = false;
                }
                end
            } else {
                dec_in
            };
            let out_end = (dec_out + bps_bytes).min(self.obuf.len());
            let outcome = dec.decode(
                &self.cbuf[dec_in..in_end],
                &mut self.obuf[dec_out..out_end],
                Flush::NoFlush,
            );
            outcome.status.expect("decode failed");
            dec_in += outcome.consumed;
            if dec_in >= compressed_size {
                dec_avail_in = false;
            }
            if outcome.produced > 0 {
                dec_out += outcome.produced;
                dec_avail_out = true;
            } else {
                dec_avail_out = false;
            }
        }

        let outcome = dec.decode(
            &self.cbuf[dec_in..compressed_size],
            &mut self.obuf[dec_out..],
            Flush::Flush,
        );
        outcome.status.expect("final decode failed");
        dec_out += outcome.produced;

        assert_eq!(
            &self.ubuf[..self.ibuf_len],
            &self.obuf[..self.ibuf_len],
            "small buffer round-trip mismatch (flags={}, bps={}, bs={}, rsi={})",
            self.flags,
            self.bits_per_sample,
            self.block_size,
            self.rsi
        );
        dec_out
    }

    pub fn encode_decode_large(&mut self) -> usize {
        let compressed_len =
            buffer_encode(self.params(), &self.ubuf[..self.ibuf_len], &mut self.cbuf)
                .expect("buffer_encode failed");
        let decoded_len =
            buffer_decode(self.params(), &self.cbuf[..compressed_len], &mut self.obuf)
                .expect("buffer_decode failed");

        assert_eq!(
            &self.ubuf[..self.ibuf_len],
            &self.obuf[..self.ibuf_len],
            "large buffer round-trip mismatch (flags={}, bps={}, bs={}, rsi={})",
            self.flags,
            self.bits_per_sample,
            self.block_size,
            self.rsi
        );
        decoded_len
    }
}

pub fn check_preprocess_flag() -> u32 {
    AEC_DATA_PREPROCESS
}
