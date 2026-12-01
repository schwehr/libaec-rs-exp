mod common;

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use libaec_rs::cli::{run_cli, usage_text};

fn temp_path(name: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!(
        "libaec_rs_cli_test_{}_{}",
        std::process::id(),
        name
    ));
    p
}

#[test]
fn cli_roundtrip_all_flags_and_binary() {
    assert!(usage_text().contains("SYNOPSIS"));

    let in_file = temp_path("in8.dat");
    let rz_file = temp_path("out8.rz");
    let dec_file = temp_path("dec8.dat");

    let sample_data: Vec<u8> = (0..512u32).map(|i| (i * 3) as u8).collect();
    fs::write(&in_file, &sample_data).unwrap();

    // Direct run_cli with attached and separate options, small buffer chunk `-b 16`
    run_cli(&[
        "-n",
        "8",
        "-j8",
        "-r",
        "4",
        "-b",
        "16",
        "-N",
        in_file.to_str().unwrap(),
        rz_file.to_str().unwrap(),
    ])
    .unwrap();

    run_cli(&[
        "-d",
        "-n8",
        "-j",
        "8",
        "-r4",
        "-b16",
        "-N",
        rz_file.to_str().unwrap(),
        dec_file.to_str().unwrap(),
    ])
    .unwrap();
    assert_eq!(fs::read(&dec_file).unwrap(), sample_data);

    // Test 24-bit 3-byte MSB signed
    let in24 = temp_path("in24.dat");
    let rz24 = temp_path("out24.rz");
    let dec24 = temp_path("dec24.dat");
    let data24: Vec<u8> = (0..192u8).collect();
    fs::write(&in24, &data24).unwrap();
    run_cli(&[
        "-3",
        "-m",
        "-s",
        "-n24",
        "-j8",
        "-r2",
        in24.to_str().unwrap(),
        rz24.to_str().unwrap(),
    ])
    .unwrap();
    run_cli(&[
        "-d",
        "-3",
        "-m",
        "-s",
        "-n24",
        "-j8",
        "-r2",
        rz24.to_str().unwrap(),
        dec24.to_str().unwrap(),
    ])
    .unwrap();
    assert_eq!(fs::read(&dec24).unwrap(), data24);

    // Test -p (AEC_PAD_RSI) decoding official CCSDS padded vector via CLI
    let extp = common::test_data_dir().join("ExtendedParameters");
    let dec_sar = temp_path("sar32bit.dec");
    run_cli(&[
        "-d",
        "-p",
        "-n32",
        "-j16",
        "-r256",
        extp.join("sar32bit.j16.r256.rz").to_str().unwrap(),
        dec_sar.to_str().unwrap(),
    ])
    .unwrap();
    let expected_sar = fs::read(extp.join("sar32bit.dat")).unwrap();
    assert_eq!(
        &fs::read(&dec_sar).unwrap()[..expected_sar.len()],
        &expected_sar[..]
    );
    let _ = fs::remove_file(dec_sar);

    // 16-bit and restricted 4-bit
    let in16 = temp_path("in16.dat");
    let rz16 = temp_path("out16.rz");
    let dec16 = temp_path("dec16.dat");
    let data16: Vec<u8> = (0..128u8).collect();
    fs::write(&in16, &data16).unwrap();
    run_cli(&[
        "-n16",
        "-j8",
        "-r2",
        "-b8",
        in16.to_str().unwrap(),
        rz16.to_str().unwrap(),
    ])
    .unwrap();
    run_cli(&[
        "-d",
        "-n16",
        "-j8",
        "-r2",
        "-b8",
        rz16.to_str().unwrap(),
        dec16.to_str().unwrap(),
    ])
    .unwrap();
    assert_eq!(fs::read(&dec16).unwrap(), data16);

    // Run compiled graec binary on CCSDS 4-bit restricted test vector!
    let allo = common::test_data_dir().join("AllOptions");
    let graec_bin = env!("CARGO_BIN_EXE_graec");
    let bin_rz = temp_path("bin_n04_rest.rz");
    let bin_dat = temp_path("bin_n04_rest.dat");
    let dat_src = allo.join("test_p256n04.dat");
    let expected_rz = allo.join("test_p256n04-restricted.rz");

    let status = Command::new(graec_bin)
        .args([
            "-t",
            "-n4",
            "-j16",
            "-r16",
            dat_src.to_str().unwrap(),
            bin_rz.to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(fs::read(&bin_rz).unwrap(), fs::read(&expected_rz).unwrap());

    let status = Command::new(graec_bin)
        .args([
            "-d",
            "-t",
            "-n4",
            "-j16",
            "-r16",
            bin_rz.to_str().unwrap(),
            bin_dat.to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let expected_dat = fs::read(&dat_src).unwrap();
    assert_eq!(
        &fs::read(&bin_dat).unwrap()[..expected_dat.len()],
        &expected_dat[..]
    );

    // Also test failing CLI invocation via binary so `src/bin/graec.rs` error path is covered!
    let bad_status = Command::new(graec_bin)
        .args(["-Z", "a", "b"])
        .status()
        .unwrap();
    assert!(!bad_status.success());

    for f in [
        in_file, rz_file, dec_file, in24, rz24, dec24, in16, rz16, dec16, bin_rz, bin_dat,
    ] {
        let _ = fs::remove_file(f);
    }
}

#[test]
fn cli_error_paths() {
    assert!(run_cli(&["only_one"]).is_err());
    assert!(run_cli(&["pos_before_end", "in", "out"]).is_err());
    assert!(run_cli(&["-Z", "in", "out"]).is_err());
    assert!(run_cli(&["-n", "-j", "in", "out"]).is_err());
    assert!(run_cli(&["-n", "abc", "in", "out"]).is_err());
    assert!(run_cli(&["-b", "0", "in", "out"]).is_err());
    assert!(run_cli(&["-n", "25", "-3", "in", "out"]).is_err());
    assert!(run_cli(&["-n", "32", "in", "out"]).is_err()); // missing input file

    let empty_in = temp_path("empty.dat");
    fs::write(&empty_in, []).unwrap();
    // Output file cannot be created (directory path)
    let dir_out = std::env::temp_dir();
    assert!(run_cli(&[empty_in.to_str().unwrap(), dir_out.to_str().unwrap()]).is_err());

    // Init failure (encode & decode)
    let valid_out = temp_path("unused.out");
    assert!(run_cli(&[
        "-n0",
        empty_in.to_str().unwrap(),
        valid_out.to_str().unwrap()
    ])
    .is_err());
    assert!(run_cli(&[
        "-d",
        "-n0",
        empty_in.to_str().unwrap(),
        valid_out.to_str().unwrap()
    ])
    .is_err());

    // Buffer size overflow check
    let max_str = usize::MAX.to_string();
    assert!(run_cli(&[
        "-n16",
        "-b",
        &max_str,
        empty_in.to_str().unwrap(),
        valid_out.to_str().unwrap(),
    ])
    .is_err());

    // Corrupt decode input
    let corrupt = temp_path("corrupt.rz");
    fs::write(&corrupt, [0x40u8; 32]).unwrap();
    assert!(run_cli(&[
        "-d",
        "-n8",
        "-j8",
        "-r1",
        "-N",
        corrupt.to_str().unwrap(),
        valid_out.to_str().unwrap(),
    ])
    .is_err());

    // Directory as input triggers read io_err; -b1 encode tests flush loop boundary
    assert!(run_cli(&[dir_out.to_str().unwrap(), valid_out.to_str().unwrap()]).is_err());
    let small_in = temp_path("small_in.dat");
    let small_rz = temp_path("small_out.rz");
    fs::write(&small_in, [1u8; 32]).unwrap();
    run_cli(&[
        "-b1",
        small_in.to_str().unwrap(),
        small_rz.to_str().unwrap(),
    ])
    .unwrap();
    let _ = fs::remove_file(small_in);
    let _ = fs::remove_file(small_rz);

    let _ = fs::remove_file(empty_in);
    let _ = fs::remove_file(valid_out);
    let _ = fs::remove_file(corrupt);
}
