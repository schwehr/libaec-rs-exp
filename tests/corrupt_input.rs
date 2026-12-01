use libaec_rs::{
    buffer_decode, buffer_encode, AecError, Decoder, Encoder, Flush, Params, SzError,
    AEC_DATA_3BYTE, AEC_DATA_MSB, AEC_DATA_PREPROCESS, AEC_NOT_ENFORCE, AEC_PAD_RSI,
    AEC_RESTRICTED,
};

fn put_bits(buf: &mut [u8], bitp: &mut usize, data: u32, mut n: usize) {
    while n > 0 {
        n -= 1;
        if ((data >> n) & 1) != 0 {
            buf[*bitp >> 3] |= 0x80 >> (*bitp & 7);
        }
        *bitp += 1;
    }
}

fn put_fs(buf: &mut [u8], bitp: &mut usize, fs: usize) {
    *bitp += fs;
    put_bits(buf, bitp, 1, 1);
}

#[test]
fn check_split_truncated_binary_part() {
    let mut input = [0u8; 32];
    input[0] = 0x40;
    let mut out = [0u8; 8];
    let status = buffer_decode(Params::new(8, 8, 1, 0), &input, &mut out);
    assert_eq!(status, Err(AecError::DataError));
}

#[test]
fn check_se_huge_fs_small_output() {
    let zero_len = 1usize << 20;
    let zero_chunks = (1usize << 31) / 8 / zero_len;
    let head = [0x10u8];
    let tail = [0xffu8];
    let zeros = vec![0u8; zero_len];
    let mut out = [0u8; 1];

    let mut dec = Decoder::new(Params::new(8, 8, 1, 0)).unwrap();
    let mut outcome = dec.decode(&head, &mut out, Flush::NoFlush);
    assert_eq!(outcome.status, Ok(()));

    for _ in 0..zero_chunks {
        outcome = dec.decode(&zeros, &mut out, Flush::NoFlush);
        if outcome.status.is_err() {
            break;
        }
    }
    if outcome.status.is_ok() {
        outcome = dec.decode(&tail, &mut out, Flush::NoFlush);
    }
    assert_eq!(outcome.status, Err(AecError::DataError));
}

#[test]
fn check_decode_after_error() {
    let mut input = [0u8; 128];
    let mut out = [0u8; 1024];
    let mut bitp = 0usize;

    put_bits(&mut input, &mut bitp, 1, 4);
    put_fs(&mut input, &mut bitp, 0);
    put_fs(&mut input, &mut bitp, 91);
    for _ in 0..8 {
        put_bits(&mut input, &mut bitp, 1, 4);
        for _ in 0..4 {
            put_fs(&mut input, &mut bitp, 0);
        }
    }

    let mut dec = Decoder::new(Params::new(8, 8, 1, 0)).unwrap();
    let o1 = dec.decode(&input, &mut out, Flush::Flush);
    assert_eq!(o1.status, Err(AecError::DataError));
    let o2 = dec.decode(&input, &mut out, Flush::Flush);
    assert_eq!(o2.status, Err(AecError::DataError));
}

#[test]
fn check_decode_range_truncated() {
    let input = [0xe0u8];
    let mut out = [0u8; 64];
    let offsets = [0usize];
    let mut dec = Decoder::new(Params::new(8, 8, 8, 0)).unwrap();
    let res = dec.decode_range(&input, &offsets, 0, &mut out);
    assert_eq!(res, Err(AecError::DataError));
}

#[test]
fn check_error_and_param_validation() {
    // Error codes, Display, Debug, Error traits
    let aec_errs = [
        (AecError::ConfError, -1),
        (AecError::StreamError, -2),
        (AecError::DataError, -3),
        (AecError::MemError, -4),
        (AecError::RsiOffsetsError, -5),
    ];
    for (err, code) in aec_errs {
        assert_eq!(err.to_code(), code);
        assert!(!format!("{err}").is_empty());
        assert!(!format!("{err:?}").is_empty());
        let cloned = err;
        assert_eq!(cloned, err);
        let dyn_err: &dyn std::error::Error = &err;
        assert!(dyn_err.source().is_none());
    }

    let sz_errs = [
        (SzError::ParamError, -1),
        (SzError::MemError, -4),
        (SzError::OutBuffFull, 2),
        (SzError::DataError, -3),
    ];
    for (err, code) in sz_errs {
        assert_eq!(err.to_code(), code);
        assert!(!format!("{err}").is_empty());
        assert!(!format!("{err:?}").is_empty());
        let cloned = err;
        assert_eq!(cloned, err);
        let dyn_err: &dyn std::error::Error = &err;
        assert!(dyn_err.source().is_none());
    }

    assert_ne!(Flush::NoFlush, Flush::Flush);
    assert!(!format!("{:?}", Flush::Flush).is_empty());
    assert!(!format!("{:?}", Params::new(8, 8, 1, 0)).is_empty());
    assert_eq!(Params::new(8, 8, 1, 0), Params::new(8, 8, 1, 0).clone());

    // Invalid params for Encoder and Decoder
    for bad in [
        Params::new(0, 8, 1, 0),
        Params::new(33, 8, 1, 0),
        Params::new(8, 8, 0, 0),
        Params::new(8, 8, 4097, 0),
        Params::new(8, 12, 1, 0), // non-standard without AEC_NOT_ENFORCE
        Params::new(8, 0, 1, AEC_NOT_ENFORCE),
        Params::new(8, 258, 1, AEC_NOT_ENFORCE),
        Params::new(8, 3, 1, AEC_NOT_ENFORCE),
        Params::new(5, 8, 1, AEC_RESTRICTED),
        Params::new(8, 8, 1, AEC_RESTRICTED),
    ] {
        assert_eq!(Encoder::new(bad).err(), Some(AecError::ConfError));
    }

    for bad in [
        Params::new(0, 8, 1, 0),
        Params::new(8, 0, 1, 0),
        Params::new(8, 3, 1, 0),
        Params::new(8, 258, 1, 0),
        Params::new(6, 8, 1, AEC_RESTRICTED),
    ] {
        assert_eq!(Decoder::new(bad).err(), Some(AecError::ConfError));
    }

    // Encoder offset & finish errors
    let mut enc = Encoder::new(Params::new(8, 8, 1, 0)).unwrap();
    assert_eq!(enc.offsets(), Err(AecError::RsiOffsetsError));
    assert_eq!(enc.enable_offsets(), Ok(()));
    assert_eq!(enc.enable_offsets(), Err(AecError::RsiOffsetsError));
    let mut out = [0u8; 0];
    enc.encode(&[1, 2, 3, 4, 5, 6, 7, 8], &mut out, Flush::Flush);
    assert_eq!(enc.finish(), Err(AecError::StreamError));

    // buffer_encode with empty output returns StreamError
    assert_eq!(
        buffer_encode(Params::new(8, 8, 1, 0), &[1, 2, 3, 4, 5, 6, 7, 8], &mut []),
        Err(AecError::StreamError)
    );

    // Decoder offset errors
    let mut dec = Decoder::new(Params::new(8, 8, 1, 0)).unwrap();
    assert_eq!(dec.offsets(), Err(AecError::RsiOffsetsError));
    assert_eq!(dec.enable_offsets(), Ok(()));
    assert_eq!(dec.enable_offsets(), Err(AecError::RsiOffsetsError));
}

#[test]
fn check_decoder_corrupt_and_partial_output_paths() {
    // 1. Trailing output bytes < bytes_per_sample => MemError
    //    Hit across UncompCopy, SplitOutput, ZeroOutput, SeDecode, LowEntropyRef, Split ref
    let mut out3 = [0u8; 3]; // 16-bit sample needs 2 bytes; 3 leaves 1 byte!
                             // Uncompressed block of 2 samples (16-bit, bs=8): ID=1111 (4 bits), followed by 2*16 bits = 36 bits
    let mut uncomp_in = [0u8; 32];
    let mut bitp = 0;
    put_bits(&mut uncomp_in, &mut bitp, 0x0f, 4);
    put_bits(&mut uncomp_in, &mut bitp, 0x1234, 16);
    put_bits(&mut uncomp_in, &mut bitp, 0x5678, 16);
    let mut dec = Decoder::new(Params::new(16, 8, 1, 0)).unwrap();
    let o = dec.decode(&uncomp_in[..5], &mut out3, Flush::Flush);
    assert_eq!(o.status, Err(AecError::MemError));
    assert_eq!(o.produced, 2);

    // Zero block -> ZeroOutput with 3-byte output buffer (16-bit)
    let mut zero_in = [0u8; 4];
    bitp = 0;
    put_bits(&mut zero_in, &mut bitp, 0, 5); // ID=0 (4 bits) + low_entropy=0 (1 bit)
    put_fs(&mut zero_in, &mut bitp, 0); // 1 zero block
    let mut dec = Decoder::new(Params::new(16, 8, 1, 0)).unwrap();
    let o = dec.decode(&zero_in, &mut out3, Flush::Flush);
    assert_eq!(o.status, Err(AecError::MemError));

    // SE block -> SeDecode with 1-byte and 3-byte output buffers (mid-pair and 2nd sample exit)
    let mut se_in = [0u8; 16];
    bitp = 0;
    put_bits(&mut se_in, &mut bitp, 1, 5); // ID=0 + 1
    for _ in 0..4 {
        put_fs(&mut se_in, &mut bitp, 0);
    }
    let mut dec = Decoder::new(Params::new(16, 8, 1, 0)).unwrap();
    let o = dec.decode(&se_in[..3], &mut out3, Flush::Flush);
    assert_eq!(o.status, Err(AecError::MemError));

    // SE block hitting mid-pair exit on even sample_counter with 0 bytes left after writing 1st sample
    let mut out2 = [0u8; 2];
    let mut dec = Decoder::new(Params::new(16, 8, 1, 0)).unwrap();
    let o1 = dec.decode(&se_in[..3], &mut out2, Flush::NoFlush);
    assert_eq!(o1.status, Ok(()));
    assert_eq!(o1.produced, 2);
    let mut out1 = [0u8; 1];
    let o2 = dec.decode(&se_in[o1.consumed..], &mut out1, Flush::NoFlush);
    assert_eq!(o2.status, Err(AecError::MemError));

    // Split k=1 with 3-byte output (hits SplitOutput avail_out < bytes_per_sample)
    let mut split_in = [0u8; 16];
    bitp = 0;
    put_bits(&mut split_in, &mut bitp, 2, 4); // k=1 => id=2
    for _ in 0..8 {
        put_fs(&mut split_in, &mut bitp, 0);
    }
    for _ in 0..8 {
        put_bits(&mut split_in, &mut bitp, 1, 1);
    }
    let mut dec = Decoder::new(Params::new(16, 8, 1, 0)).unwrap();
    let o = dec.decode(&split_in[..4], &mut out3, Flush::Flush);
    assert_eq!(o.status, Err(AecError::MemError));

    // 2. SE table overrun in fast path (m_se: BUFFERSPACE true)
    let mut se_fast_err = [0u8; 64];
    bitp = 0;
    put_bits(&mut se_fast_err, &mut bitp, 1, 4); // bps=8, id_len=3 => id=0 + 1
    put_fs(&mut se_fast_err, &mut bitp, 91); // > SE_TABLE_SIZE (90)
    assert_eq!(
        buffer_decode(Params::new(8, 8, 1, 0), &se_fast_err, &mut [0u8; 64]),
        Err(AecError::DataError)
    );

    // 3. Zero block errors: RSI overrun and zero_blocks overflow (> u32::MAX / block_size)
    let mut zero_overrun = [0u8; 32];
    bitp = 0;
    put_bits(&mut zero_overrun, &mut bitp, 0, 4); // id=0 + 0
    put_fs(&mut zero_overrun, &mut bitp, 10); // zero_blocks = 10 > rsi=2
    assert_eq!(
        buffer_decode(Params::new(8, 8, 2, 0), &zero_overrun, &mut [0u8; 64]),
        Err(AecError::DataError)
    );

    // Zero block huge FS overflowing u32::MAX / block_size in slow path
    let zero_chunk = vec![0u8; 1usize << 20];
    let mut dec = Decoder::new(Params::new(8, 8, 1, 0)).unwrap();
    let mut small_out = [0u8; 8];
    assert_eq!(
        dec.decode(&[0x00], &mut small_out, Flush::NoFlush).status,
        Ok(())
    );
    let mut res = Ok(());
    for _ in 0..64 {
        let o = dec.decode(&zero_chunk, &mut small_out, Flush::NoFlush);
        if o.status.is_err() {
            res = o.status;
            break;
        }
    }
    if res.is_ok() {
        res = dec.decode(&[0xff], &mut small_out, Flush::Flush).status;
    }
    assert_eq!(res, Err(AecError::DataError));

    // 4. Truncated inputs stopping cleanly in various slow-path states
    let mut dec = Decoder::new(Params::new(16, 8, 1, AEC_DATA_PREPROCESS)).unwrap();
    // Only 1 byte: stalls at m_id or m_low_entropy_ref
    let mut out16 = [0u8; 16];
    assert_eq!(
        dec.decode(&[0x00], &mut out16, Flush::NoFlush).status,
        Ok(())
    );
    assert_eq!(
        dec.decode(&[0x00], &mut out16, Flush::NoFlush).status,
        Ok(())
    );

    let mut dec2 = Decoder::new(Params::new(16, 8, 1, AEC_DATA_PREPROCESS)).unwrap();
    // Split block with ref present, truncated right after ID
    assert_eq!(
        dec2.decode(&[0x20], &mut out16, Flush::NoFlush).status,
        Ok(())
    );
    // Uncomp block truncated mid-sample
    let mut dec3 = Decoder::new(Params::new(16, 8, 1, 0)).unwrap();
    assert_eq!(
        dec3.decode(&[0xf0], &mut out16, Flush::NoFlush).status,
        Ok(())
    );

    // 5. decode_range error paths
    let mut dec = Decoder::new(Params::new(8, 8, 2, 0)).unwrap();
    assert_eq!(
        dec.decode_range(&[0u8; 16], &[0], 100, &mut [0u8; 8]),
        Err(AecError::DataError)
    );
    // Test seek failure inside decode_range:
    assert_eq!(
        dec.decode_range(&[0u8; 1], &[100], 0, &mut [0u8; 8]),
        Err(AecError::MemError)
    );
    // Test decode failure inside decode_range (corrupt SE block):
    let mut bad_se = [0u8; 32];
    let mut b = 0usize;
    put_bits(&mut bad_se, &mut b, 1, 4);
    put_fs(&mut bad_se, &mut b, 91);
    assert_eq!(
        dec.decode_range(&bad_se, &[0], 0, &mut [0u8; 8]),
        Err(AecError::DataError)
    );

    // 6. Test AEC_PAD_RSI and AEC_DATA_3BYTE / AEC_DATA_MSB decoding via Decoder directly
    let params = Params::new(24, 8, 1, AEC_DATA_3BYTE | AEC_DATA_MSB | AEC_PAD_RSI);
    let data: Vec<u8> = (0..24u8).collect();
    let mut enc_buf = [0u8; 128];
    let clen = buffer_encode(params, &data, &mut enc_buf).unwrap();
    let mut dec = Decoder::new(params).unwrap();
    dec.enable_offsets().unwrap();
    let mut out = vec![0u8; 24];
    let o = dec.decode(&enc_buf[..clen], &mut out, Flush::Flush);
    assert_eq!(o.status, Ok(()));
    assert_eq!(out, data);
    assert!(!dec.offsets().unwrap().is_empty());
}
