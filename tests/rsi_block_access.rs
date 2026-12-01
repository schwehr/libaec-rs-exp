use libaec_rs::{
    buffer_decode, buffer_encode, Decoder, Encoder, Flush, Params, AEC_DATA_MSB,
    AEC_DATA_PREPROCESS,
};

#[derive(Clone, Copy)]
enum DataGen {
    Zero,
    Random,
    Incr,
}

struct RsiCtx {
    nvalues: usize,
    flags: u32,
    rsi: u32,
    block_size: u32,
    bits_per_sample: u32,
    bytes_per_sample: usize,
    obuf: Vec<u8>,
    ebuf: Vec<u8>,
    dbuf: Vec<u8>,
}

impl RsiCtx {
    fn new(nvalues: usize, rsi: u32, block_size: u32, bits_per_sample: u32, flags: u32) -> Self {
        let bytes_per_sample = if bits_per_sample > 16 {
            4
        } else if bits_per_sample > 8 {
            2
        } else {
            1
        };
        let input_size = nvalues * bytes_per_sample;
        Self {
            nvalues,
            flags,
            rsi,
            block_size,
            bits_per_sample,
            bytes_per_sample,
            obuf: vec![0u8; input_size],
            ebuf: vec![0u8; input_size * 67 / 64 + 256],
            dbuf: vec![0u8; input_size],
        }
    }

    fn params(&self) -> Params {
        Params::new(self.bits_per_sample, self.block_size, self.rsi, self.flags)
    }

    fn generate(&mut self, gen: DataGen) {
        let nbytes = self.bytes_per_sample;
        let msb = (self.flags & AEC_DATA_MSB) != 0;
        let mut rng: u64 = 0x1234_5678_9abc_def0;

        for i in 0..self.nvalues {
            let value: u32 = match gen {
                DataGen::Zero => 0,
                DataGen::Random => {
                    rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                    let mask = ((1u64 << (self.bits_per_sample - 1)) - 1) as u32;
                    ((rng >> 32) as u32) & mask
                }
                DataGen::Incr => {
                    let max_val = 1usize << (self.bits_per_sample - 1);
                    (i % max_val) as u32
                }
            };
            let bytes = value.to_le_bytes();
            for j in 0..nbytes {
                if msb {
                    self.obuf[i * nbytes + j] = bytes[nbytes - j - 1];
                } else {
                    self.obuf[i * nbytes + j] = bytes[j];
                }
            }
        }
    }
}

fn check_rsi_at(ctx: &mut RsiCtx) {
    let ebuf_len = buffer_encode(ctx.params(), &ctx.obuf, &mut ctx.ebuf).unwrap();
    let dlen = buffer_decode(ctx.params(), &ctx.ebuf[..ebuf_len], &mut ctx.dbuf).unwrap();
    assert_eq!(&ctx.dbuf[..dlen], &ctx.obuf[..]);

    let mut dec = Decoder::new(ctx.params()).unwrap();
    dec.enable_offsets().unwrap();
    let o = dec.decode(&ctx.ebuf[..ebuf_len], &mut ctx.dbuf, Flush::Flush);
    assert_eq!(o.status, Ok(()));
    let offsets = dec.offsets().unwrap().to_vec();
    assert!(!offsets.is_empty());

    let rsi_len = ctx.rsi as usize * ctx.block_size as usize * ctx.bytes_per_sample;
    let mut rsi_buf = vec![0u8; rsi_len];
    for (i, &offset) in offsets.iter().enumerate() {
        let mut dec_at = Decoder::new(ctx.params()).unwrap();
        let skip = dec_at.seek(&ctx.ebuf[..ebuf_len], offset).unwrap();
        let avail_out = (ctx.dbuf.len() - i * rsi_len).min(rsi_len);
        let o = dec_at.decode(
            &ctx.ebuf[skip..ebuf_len],
            &mut rsi_buf[..avail_out],
            Flush::Flush,
        );
        assert_eq!(o.status, Ok(()));
        let expected_start = i * rsi_len;
        let check_len = o.produced.min(ctx.obuf.len() - expected_start);
        assert_eq!(
            &rsi_buf[..check_len],
            &ctx.obuf[expected_start..expected_start + check_len]
        );
    }
}

fn check_read_ranges(ctx: &mut RsiCtx) {
    let ebuf_len = buffer_encode(ctx.params(), &ctx.obuf, &mut ctx.ebuf).unwrap();
    let mut dec = Decoder::new(ctx.params()).unwrap();
    dec.enable_offsets().unwrap();
    let o = dec.decode(&ctx.ebuf[..ebuf_len], &mut ctx.dbuf, Flush::Flush);
    assert_eq!(o.status, Ok(()));
    let offsets = dec.offsets().unwrap().to_vec();

    let wanted = 3usize.min(ctx.obuf.len());
    let slice_size = if ctx
        .obuf
        .len()
        .is_multiple_of((ctx.obuf.len() / wanted) * wanted)
    {
        ctx.obuf.len() / wanted
    } else {
        ctx.obuf.len() / wanted + 1
    };

    let mut slices = Vec::new();
    let mut pos = 0usize;
    while pos < ctx.obuf.len() {
        let sz = slice_size.min(ctx.obuf.len() - pos);
        slices.push((pos, sz));
        pos += sz;
    }

    let mut dec_read = Decoder::new(ctx.params()).unwrap();
    let mut stream_out = vec![0u8; ctx.obuf.len()];
    for &(off, sz) in &slices {
        let written = dec_read
            .decode_range(
                &ctx.ebuf[..ebuf_len],
                &offsets,
                off,
                &mut stream_out[off..off + sz],
            )
            .unwrap();
        assert_eq!(written, sz);
    }
    assert_eq!(stream_out, ctx.obuf);

    for &(off, sz) in &slices {
        let mut buf = vec![0u8; sz];
        dec_read
            .decode_range(&ctx.ebuf[..ebuf_len], &offsets, off, &mut buf)
            .unwrap();
        assert_eq!(buf, ctx.obuf[off..off + sz]);
    }
}

fn check_offsets_match(ctx: &mut RsiCtx) {
    let mut enc = Encoder::new(ctx.params()).unwrap();
    enc.enable_offsets().unwrap();
    let (_, ebuf_len) = enc.encode(&ctx.obuf, &mut ctx.ebuf, Flush::Flush);
    let enc_offsets = enc.offsets().unwrap().to_vec();
    enc.finish().unwrap();

    let mut dec = Decoder::new(ctx.params()).unwrap();
    dec.enable_offsets().unwrap();
    let o = dec.decode(&ctx.ebuf[..ebuf_len], &mut ctx.dbuf, Flush::Flush);
    assert_eq!(o.status, Ok(()));
    let dec_offsets = dec.offsets().unwrap().to_vec();

    assert_eq!(enc_offsets, dec_offsets);
}

#[test]
fn check_rsi_block_access_suite() {
    let cases = [
        (1usize, 1u32, 8u32, 1u32),
        (255, 2, 8, 7),
        (256, 255, 16, 8),
        (255 * 10, 2, 16, 9),
        (256 * 10, 256, 32, 15),
        (256 * 10, 512, 64, 16),
        (67000, 1024, 64, 17),
        (256 * 10, 2, 8, 23),
        (256 * 10, 4095, 16, 24),
        (256 * 10, 4096, 32, 25),
        (255 * 10, 255, 64, 31),
        (67000, 4096, 64, 32),
    ];

    for (nvalues, rsi, bs, bps) in cases {
        for gen in [DataGen::Zero, DataGen::Random, DataGen::Incr] {
            let mut ctx = RsiCtx::new(nvalues, rsi, bs, bps, AEC_DATA_PREPROCESS);
            ctx.generate(gen);
            check_rsi_at(&mut ctx);
            check_read_ranges(&mut ctx);
            check_offsets_match(&mut ctx);
        }
    }

    // Also test zero block immediately followed by non-zero block at end of RSI,
    // verifying encoder offsets match decoder offsets on streaming and full buffer!
    let params = Params::new(8, 8, 3, AEC_DATA_PREPROCESS);
    let mut data = vec![0u8; 3 * 8 * 2];
    data[16] = 77; // RSI 0 block 0..1 zero, block 2 non-zero!
    data[24] = 11;
    let mut ebuf = vec![0u8; 256];
    let mut enc = Encoder::new(params).unwrap();
    enc.enable_offsets().unwrap();
    let (_, elen) = enc.encode(&data, &mut ebuf, Flush::Flush);
    let enc_offsets = enc.offsets().unwrap().to_vec();
    enc.finish().unwrap();

    let mut dec = Decoder::new(params).unwrap();
    dec.enable_offsets().unwrap();
    let mut dbuf = vec![0u8; data.len()];
    let o = dec.decode(&ebuf[..elen], &mut dbuf, Flush::Flush);
    assert_eq!(o.status, Ok(()));
    assert_eq!(dbuf, data);
    assert_eq!(enc_offsets, dec.offsets().unwrap());

    // And test range decode without PP (ref_present = false)
    let params_nopp = Params::new(8, 8, 2, 0);
    let data_nopp: Vec<u8> = (0..32u8).collect();
    let mut comp = vec![0u8; 128];
    let mut enc2 = Encoder::new(params_nopp).unwrap();
    enc2.enable_offsets().unwrap();
    let (_, clen) = enc2.encode(&data_nopp, &mut comp, Flush::Flush);
    let offs2 = enc2.offsets().unwrap().to_vec();
    enc2.finish().unwrap();

    let mut dec2 = Decoder::new(params_nopp).unwrap();
    let mut slice_out = vec![0u8; 10];
    let n = dec2
        .decode_range(&comp[..clen], &offs2, 13, &mut slice_out)
        .unwrap();
    assert_eq!(n, 10);
    assert_eq!(slice_out, data_nopp[13..23]);
    assert_eq!(dec2.total_in(), 0);
    assert_eq!(dec2.total_out(), 10);
}
