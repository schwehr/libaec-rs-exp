mod common;

use std::fs;

use libaec_rs::{
    sz_compress, sz_decompress, sz_encoder_enabled, SzError, SzParams, SZ_ALLOW_K13_OPTION_MASK,
    SZ_EC_OPTION_MASK, SZ_LSB_OPTION_MASK, SZ_MSB_OPTION_MASK, SZ_NN_OPTION_MASK,
    SZ_RAW_OPTION_MASK,
};

#[test]
fn check_szcomp_sar32bit() {
    assert!(sz_encoder_enabled());

    let path = common::test_data_dir()
        .join("ExtendedParameters")
        .join("sar32bit.dat");
    let source = fs::read(&path).unwrap();
    let param = SzParams::new(
        SZ_RAW_OPTION_MASK | SZ_MSB_OPTION_MASK | SZ_NN_OPTION_MASK,
        64,
        8,
        8 * 128,
    );

    let mut comp = vec![0u8; source.len() + source.len() / 10];
    let comp_len = sz_compress(&mut comp, &source, &param).unwrap();

    let mut dest = vec![0u8; source.len()];
    let dec_len = sz_decompress(&mut dest, &comp[..comp_len], &param).unwrap();
    assert_eq!(dec_len, source.len());
    assert_eq!(dest, source);
}

#[test]
fn check_sz_input_negative_and_truncated_padded() {
    let bad = [
        SzParams::new(0, 8, 8, -100),
        SzParams::new(0, 8, 8, 4097),
        SzParams::new(0, 8, -2, 10),
        SzParams::new(0, 8, 3, 10),
        SzParams::new(0, -8, 8, 10),
        SzParams::new(0, 40, 8, 10),
        SzParams::new(0, 8, 258, 258),
    ];
    let source = [0u8; 200];
    let mut dest = [0u8; 4096];

    for p in &bad {
        assert_eq!(
            sz_compress(&mut dest, &source, p).err().map(|(e, _)| e),
            Some(SzError::ParamError)
        );
        assert_eq!(
            sz_decompress(&mut dest, &source, p),
            Err(SzError::ParamError)
        );
    }

    // Truncated padded scanlines (from check_sz_input.c)
    let param = SzParams::new(SZ_MSB_OPTION_MASK | SZ_NN_OPTION_MASK, 8, 8, 10);
    let npixels = 1000usize;
    let source: Vec<u8> = (0..npixels).map(|i| ((i * i) / 7) as u8).collect();
    let mut comp = vec![0u8; 2 * npixels];
    let comp_len = sz_compress(&mut comp, &source, &param).unwrap();

    let mut dest = vec![0u8; npixels];
    let full_len = sz_decompress(&mut dest, &comp[..comp_len], &param).unwrap();
    assert_eq!(full_len, npixels);
    assert_eq!(dest, source);

    let trunc_len = sz_decompress(&mut dest, &comp[..comp_len / 2], &param).unwrap();
    assert!(trunc_len < npixels);
    assert_eq!(dest[..trunc_len], source[..trunc_len]);
}

#[test]
fn check_sz_all_bit_depths_and_errors() {
    // 8, 16, 24 (stored in 4 bytes), 32 (interleaved) bits with both NN and EC, padded and unpadded
    for bpp in [8, 16, 24, 32, 64] {
        for mask in [
            SZ_NN_OPTION_MASK | SZ_MSB_OPTION_MASK | SZ_ALLOW_K13_OPTION_MASK,
            SZ_EC_OPTION_MASK | SZ_LSB_OPTION_MASK,
        ] {
            for pps in [16, 20] {
                let param = SzParams::new(mask, bpp, 8, pps);
                let elem_bytes = match bpp {
                    8 => 1,
                    16 => 2,
                    24 | 32 => 4,
                    64 => 8,
                    _ => unreachable!(),
                };
                let n = 100 * elem_bytes;
                let source: Vec<u8> = (0..n)
                    .map(|i| {
                        if bpp == 24
                            && (i % 4
                                == if (mask & SZ_MSB_OPTION_MASK) != 0 {
                                    0
                                } else {
                                    3
                                })
                        {
                            0
                        } else {
                            (i * 13) as u8
                        }
                    })
                    .collect();
                let mut comp = vec![0u8; n * 2 + 256];
                let clen = sz_compress(&mut comp, &source, &param).unwrap();
                let mut out = vec![0u8; n];
                let dlen = sz_decompress(&mut out, &comp[..clen], &param).unwrap();
                assert_eq!(dlen, n);
                assert_eq!(out, source);
            }
        }
    }

    // source.len() not divisible by pixel_size (16-bit expects 2-byte alignment)
    let param16 = SzParams::new(SZ_NN_OPTION_MASK, 16, 8, 8);
    assert_eq!(
        sz_compress(&mut [0u8; 64], &[1, 2, 3], &param16)
            .err()
            .map(|(e, _)| e),
        Some(SzError::ParamError)
    );

    // Output buffer too small => OutBuffFull
    let param8 = SzParams::new(SZ_NN_OPTION_MASK, 8, 8, 8);
    let src: Vec<u8> = (0..64u8).collect();
    let err = sz_compress(&mut [0u8; 2], &src, &param8).unwrap_err();
    assert_eq!(err.0, SzError::OutBuffFull);

    // sz_decompress mapping DataError, MemError, ConfError
    let mut bad_dest = [0u8; 3]; // 16-bit unpadded 3-byte dest leaves trailing 1 byte -> MemError
    let mut comp = [0u8; 64];
    let clen = sz_compress(
        &mut comp,
        &[1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0, 7, 0, 8, 0],
        &param16,
    )
    .unwrap();
    assert_eq!(
        sz_decompress(&mut bad_dest, &comp[..clen], &param16),
        Err(SzError::MemError)
    );
    // ppb=258 passes check_params (even <= 4096) wait: no, check_params doesn't reject 258,
    // so Decoder::new rejects 258 -> ConfError -> ParamError!
    assert_eq!(
        sz_decompress(
            &mut [0u8; 16],
            &comp[..clen],
            &SzParams::new(0, 8, 258, 258)
        ),
        Err(SzError::ParamError)
    );
    // Corrupt compressed stream -> DataError
    assert_eq!(
        sz_decompress(&mut [0u8; 16], &[0x40; 32], &SzParams::new(0, 8, 8, 8)),
        Err(SzError::DataError)
    );
}
