mod common;

use std::fs;
use std::path::Path;

use libaec_rs::{
    buffer_decode, buffer_encode, Params, AEC_DATA_PREPROCESS, AEC_PAD_RSI, AEC_RESTRICTED,
};

fn read_bytes(path: &Path) -> Vec<u8> {
    fs::read(path).unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()))
}

fn check_decode(rz_path: &Path, dat_path: &Path, params: Params) {
    let rz = read_bytes(rz_path);
    let expected = read_bytes(dat_path);
    let mut out = vec![0u8; expected.len() + 256];
    let n = buffer_decode(params, &rz, &mut out)
        .unwrap_or_else(|e| panic!("decode failed for {}: {e}", rz_path.display()));
    assert!(
        n >= expected.len(),
        "decoded length {n} < expected {} for {}",
        expected.len(),
        rz_path.display()
    );
    assert_eq!(
        &out[..expected.len()],
        &expected[..],
        "decoded mismatch for {}",
        rz_path.display()
    );
}

fn check_codec(rz_path: &Path, dat_path: &Path, params: Params) {
    let expected_rz = read_bytes(rz_path);
    let dat = read_bytes(dat_path);
    let mut encoded = vec![0u8; dat.len() * 2 + 256];
    let n = buffer_encode(params, &dat, &mut encoded)
        .unwrap_or_else(|e| panic!("encode failed for {}: {e}", dat_path.display()));
    assert_eq!(
        &encoded[..n],
        &expected_rz[..],
        "bit-exact encode mismatch for {}",
        rz_path.display()
    );
    check_decode(rz_path, dat_path, params);
}

fn check_cosdec(rz_path: &Path, dat_path: &Path, params: Params) {
    let expected_rz = read_bytes(rz_path);
    let dat = read_bytes(dat_path);
    let mut encoded = vec![0u8; dat.len() * 2 + 256];
    let n = buffer_encode(params, &dat, &mut encoded)
        .unwrap_or_else(|e| panic!("encode failed for {}: {e}", dat_path.display()));
    assert_eq!(
        n,
        expected_rz.len(),
        "encoded size mismatch for {}",
        rz_path.display()
    );
    check_decode(rz_path, dat_path, params);
}

#[test]
fn ccsds_all_options() {
    let allo = common::test_data_dir().join("AllOptions");

    for i in 1..=4u32 {
        let uf = allo.join(format!("test_p256n{i:02}.dat"));
        let basic_rz = allo.join(format!("test_p256n{i:02}-basic.rz"));
        let rest_rz = allo.join(format!("test_p256n{i:02}-restricted.rz"));

        check_codec(&basic_rz, &uf, Params::new(i, 16, 16, AEC_DATA_PREPROCESS));
        check_codec(
            &rest_rz,
            &uf,
            Params::new(i, 16, 16, AEC_DATA_PREPROCESS | AEC_RESTRICTED),
        );
    }

    for i in 5..=16u32 {
        let uf = allo.join(format!("test_p256n{i:02}.dat"));
        let rz = allo.join(format!("test_p256n{i:02}.rz"));
        check_cosdec(&rz, &uf, Params::new(i, 16, 16, AEC_DATA_PREPROCESS));
    }

    for i in 17..=24u32 {
        let uf = allo.join(format!("test_p512n{i:02}.dat"));
        let rz = allo.join(format!("test_p512n{i:02}.rz"));
        check_cosdec(&rz, &uf, Params::new(i, 16, 32, AEC_DATA_PREPROCESS));
    }
}

#[test]
fn ccsds_low_entropy_options() {
    let lowe = common::test_data_dir().join("LowEntropyOptions");

    for set in 1..=3 {
        let uf = lowe.join(format!("Lowset{set}_8bit.dat"));
        for bps in 1..=4u32 {
            let basic_rz = lowe.join(format!("Lowset{set}_8bit.n{bps:02}-basic.rz"));
            let rest_rz = lowe.join(format!("Lowset{set}_8bit.n{bps:02}-restricted.rz"));

            check_codec(
                &basic_rz,
                &uf,
                Params::new(bps, 16, 64, AEC_DATA_PREPROCESS),
            );
            check_codec(
                &rest_rz,
                &uf,
                Params::new(bps, 16, 64, AEC_DATA_PREPROCESS | AEC_RESTRICTED),
            );
        }
        for bps in 5..=8u32 {
            let rz = lowe.join(format!("Lowset{set}_8bit.n{bps:02}.rz"));
            check_codec(&rz, &uf, Params::new(bps, 16, 64, AEC_DATA_PREPROCESS));
        }
    }
}

#[test]
fn ccsds_extended_parameters() {
    let extp = common::test_data_dir().join("ExtendedParameters");
    let uf = extp.join("sar32bit.dat");

    check_decode(
        &extp.join("sar32bit.j16.r256.rz"),
        &uf,
        Params::new(32, 16, 256, AEC_DATA_PREPROCESS | AEC_PAD_RSI),
    );
    check_decode(
        &extp.join("sar32bit.j64.r4096.rz"),
        &uf,
        Params::new(32, 64, 4096, AEC_DATA_PREPROCESS | AEC_PAD_RSI),
    );
}
