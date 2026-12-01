#![allow(clippy::missing_safety_doc)]

use std::ffi::c_int;

pub use aec_ffi_core::{aec_stream, internal_state};

#[no_mangle]
pub unsafe extern "C" fn aec_encode_init(strm: *mut aec_stream) -> c_int {
    aec_ffi_core::aec_encode_init(strm)
}

#[no_mangle]
pub unsafe extern "C" fn aec_encode_enable_offsets(strm: *mut aec_stream) -> c_int {
    aec_ffi_core::aec_encode_enable_offsets(strm)
}

#[no_mangle]
pub unsafe extern "C" fn aec_encode_count_offsets(
    strm: *mut aec_stream,
    rsi_offsets_count: *mut usize,
) -> c_int {
    aec_ffi_core::aec_encode_count_offsets(strm, rsi_offsets_count)
}

#[no_mangle]
pub unsafe extern "C" fn aec_encode_get_offsets(
    strm: *mut aec_stream,
    rsi_offsets: *mut usize,
    rsi_offsets_count: usize,
) -> c_int {
    aec_ffi_core::aec_encode_get_offsets(strm, rsi_offsets, rsi_offsets_count)
}

#[no_mangle]
pub unsafe extern "C" fn aec_buffer_seek(strm: *mut aec_stream, offset: usize) -> c_int {
    aec_ffi_core::aec_buffer_seek(strm, offset)
}

#[no_mangle]
pub unsafe extern "C" fn aec_encode(strm: *mut aec_stream, flush: c_int) -> c_int {
    aec_ffi_core::aec_encode(strm, flush)
}

#[no_mangle]
pub unsafe extern "C" fn aec_encode_end(strm: *mut aec_stream) -> c_int {
    aec_ffi_core::aec_encode_end(strm)
}

#[no_mangle]
pub unsafe extern "C" fn aec_decode_init(strm: *mut aec_stream) -> c_int {
    aec_ffi_core::aec_decode_init(strm)
}

#[no_mangle]
pub unsafe extern "C" fn aec_decode_enable_offsets(strm: *mut aec_stream) -> c_int {
    aec_ffi_core::aec_decode_enable_offsets(strm)
}

#[no_mangle]
pub unsafe extern "C" fn aec_decode_count_offsets(
    strm: *mut aec_stream,
    rsi_offsets_count: *mut usize,
) -> c_int {
    aec_ffi_core::aec_decode_count_offsets(strm, rsi_offsets_count)
}

#[no_mangle]
pub unsafe extern "C" fn aec_decode_get_offsets(
    strm: *mut aec_stream,
    rsi_offsets: *mut usize,
    rsi_offsets_count: usize,
) -> c_int {
    aec_ffi_core::aec_decode_get_offsets(strm, rsi_offsets, rsi_offsets_count)
}

#[no_mangle]
pub unsafe extern "C" fn aec_decode(strm: *mut aec_stream, flush: c_int) -> c_int {
    aec_ffi_core::aec_decode(strm, flush)
}

#[no_mangle]
pub unsafe extern "C" fn aec_decode_range(
    strm: *mut aec_stream,
    rsi_offsets: *const usize,
    rsi_offsets_count: usize,
    pos: usize,
    size: usize,
) -> c_int {
    aec_ffi_core::aec_decode_range(strm, rsi_offsets, rsi_offsets_count, pos, size)
}

#[no_mangle]
pub unsafe extern "C" fn aec_decode_end(strm: *mut aec_stream) -> c_int {
    aec_ffi_core::aec_decode_end(strm)
}

#[no_mangle]
pub unsafe extern "C" fn aec_buffer_encode(strm: *mut aec_stream) -> c_int {
    aec_ffi_core::aec_buffer_encode(strm)
}

#[no_mangle]
pub unsafe extern "C" fn aec_buffer_decode(strm: *mut aec_stream) -> c_int {
    aec_ffi_core::aec_buffer_decode(strm)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr;

    fn zeroed_stream() -> aec_stream {
        aec_stream {
            next_in: ptr::null(),
            avail_in: 0,
            total_in: 0,
            next_out: ptr::null_mut(),
            avail_out: 0,
            total_out: 0,
            bits_per_sample: 8,
            block_size: 8,
            rsi: 2,
            flags: 8, // AEC_DATA_PREPROCESS
            state: ptr::null_mut(),
        }
    }

    #[test]
    fn capi_full_roundtrip_and_offsets_seek_range() {
        let input: Vec<u8> = (0..64u8).collect();
        let mut comp = vec![0u8; 256];
        let mut strm = zeroed_stream();
        strm.next_in = input.as_ptr();
        strm.avail_in = input.len();
        strm.next_out = comp.as_mut_ptr();
        strm.avail_out = comp.len();

        assert_eq!(unsafe { aec_encode_init(&mut strm) }, 0);
        assert_eq!(unsafe { aec_encode_enable_offsets(&mut strm) }, 0);
        assert_eq!(unsafe { aec_encode_enable_offsets(&mut strm) }, -5);
        assert_eq!(unsafe { aec_encode(&mut strm, 0) }, 0);
        assert_eq!(unsafe { aec_encode(&mut strm, 1) }, 0);

        let mut enc_count = 0usize;
        assert_eq!(
            unsafe { aec_encode_count_offsets(&mut strm, &mut enc_count) },
            0
        );
        assert!(enc_count >= 2);
        let mut enc_offsets = vec![0usize; enc_count];
        assert_eq!(
            unsafe { aec_encode_get_offsets(&mut strm, enc_offsets.as_mut_ptr(), enc_count) },
            0
        );
        assert_eq!(unsafe { aec_encode_end(&mut strm) }, 0);
        let comp_len = strm.total_out;

        // Decode with offsets
        let mut dec_out = vec![0u8; input.len()];
        let mut dstrm = zeroed_stream();
        dstrm.next_in = comp.as_ptr();
        dstrm.avail_in = comp_len;
        dstrm.next_out = dec_out.as_mut_ptr();
        dstrm.avail_out = dec_out.len();

        assert_eq!(unsafe { aec_decode_init(&mut dstrm) }, 0);
        assert_eq!(unsafe { aec_decode_enable_offsets(&mut dstrm) }, 0);
        assert_eq!(unsafe { aec_decode_enable_offsets(&mut dstrm) }, -5);
        assert_eq!(unsafe { aec_decode(&mut dstrm, 0) }, 0);
        assert_eq!(unsafe { aec_decode(&mut dstrm, 1) }, 0);

        let mut dec_count = 0usize;
        assert_eq!(
            unsafe { aec_decode_count_offsets(&mut dstrm, &mut dec_count) },
            0
        );
        assert_eq!(dec_count, enc_count);
        let mut dec_offsets = vec![0usize; dec_count];
        assert_eq!(
            unsafe { aec_decode_get_offsets(&mut dstrm, dec_offsets.as_mut_ptr(), dec_count) },
            0
        );
        assert_eq!(dec_offsets, enc_offsets);
        assert_eq!(dec_out, input);

        // Seek to second RSI and decode
        let mut seek_out = vec![0u8; 16];
        let mut sstrm = zeroed_stream();
        sstrm.next_in = comp.as_ptr();
        sstrm.avail_in = comp_len;
        sstrm.next_out = seek_out.as_mut_ptr();
        sstrm.avail_out = seek_out.len();
        assert_eq!(unsafe { aec_decode_init(&mut sstrm) }, 0);
        assert_eq!(unsafe { aec_buffer_seek(&mut sstrm, dec_offsets[1]) }, 0);
        assert_eq!(unsafe { aec_decode(&mut sstrm, 1) }, 0);
        assert_eq!(seek_out, input[16..32]);
        assert_eq!(unsafe { aec_decode_end(&mut sstrm) }, 0);

        // Decode range
        let mut range_out = vec![0u8; 20];
        dstrm.next_in = comp.as_ptr();
        dstrm.avail_in = comp_len;
        dstrm.next_out = range_out.as_mut_ptr();
        dstrm.avail_out = range_out.len();
        dstrm.total_out = 0;
        assert_eq!(
            unsafe { aec_decode_range(&mut dstrm, dec_offsets.as_ptr(), dec_count, 5, 20) },
            0
        );
        assert_eq!(dstrm.total_out, 20);
        assert_eq!(range_out, input[5..25]);

        // Zero-length range
        assert_eq!(
            unsafe { aec_decode_range(&mut dstrm, dec_offsets.as_ptr(), dec_count, 0, 0) },
            0
        );
        assert_eq!(unsafe { aec_decode_end(&mut dstrm) }, 0);

        // Buffer encode / decode helpers
        let mut bcomp = vec![0u8; 256];
        let mut bdec = vec![0u8; input.len()];
        let mut bstrm = zeroed_stream();
        bstrm.next_in = input.as_ptr();
        bstrm.avail_in = input.len();
        bstrm.next_out = bcomp.as_mut_ptr();
        bstrm.avail_out = bcomp.len();
        assert_eq!(unsafe { aec_buffer_encode(&mut bstrm) }, 0);

        let mut bdstrm = zeroed_stream();
        bdstrm.next_in = bcomp.as_ptr();
        bdstrm.avail_in = bstrm.total_out;
        bdstrm.next_out = bdec.as_mut_ptr();
        bdstrm.avail_out = bdec.len();
        assert_eq!(unsafe { aec_buffer_decode(&mut bdstrm) }, 0);
        assert_eq!(bdec, input);
    }

    #[test]
    fn capi_null_and_error_branches() {
        unsafe {
            assert_eq!(aec_encode_init(ptr::null_mut()), -2);
            assert_eq!(aec_decode_init(ptr::null_mut()), -2);
            assert_eq!(aec_buffer_encode(ptr::null_mut()), -2);
            assert_eq!(aec_buffer_decode(ptr::null_mut()), -2);
            assert_eq!(aec_encode_enable_offsets(ptr::null_mut()), -2);
            assert_eq!(
                aec_encode_count_offsets(ptr::null_mut(), ptr::null_mut()),
                -2
            );
            assert_eq!(
                aec_encode_get_offsets(ptr::null_mut(), ptr::null_mut(), 0),
                -2
            );
            assert_eq!(aec_encode(ptr::null_mut(), 0), -2);
            assert_eq!(aec_encode_end(ptr::null_mut()), -2);
            assert_eq!(aec_decode_enable_offsets(ptr::null_mut()), -2);
            assert_eq!(
                aec_decode_count_offsets(ptr::null_mut(), ptr::null_mut()),
                -2
            );
            assert_eq!(
                aec_decode_get_offsets(ptr::null_mut(), ptr::null_mut(), 0),
                -2
            );
            assert_eq!(aec_buffer_seek(ptr::null_mut(), 0), -2);
            assert_eq!(aec_decode(ptr::null_mut(), 0), -2);
            assert_eq!(aec_decode_range(ptr::null_mut(), ptr::null(), 0, 0, 0), -2);
            assert_eq!(aec_decode_end(ptr::null_mut()), -2);

            let mut bad = zeroed_stream();
            bad.bits_per_sample = 0;
            assert_eq!(aec_buffer_encode(&mut bad), -1);
            assert_eq!(aec_buffer_decode(&mut bad), -1);

            let mut strm = zeroed_stream();
            assert_eq!(aec_encode_init(&mut strm), 0);
            assert_eq!(aec_encode_count_offsets(&mut strm, ptr::null_mut()), -5);
            let mut cnt = 99usize;
            assert_eq!(aec_encode_count_offsets(&mut strm, &mut cnt), -5);
            assert_eq!(cnt, 0);
            assert_eq!(aec_encode_get_offsets(&mut strm, ptr::null_mut(), 0), -5);
            assert_eq!(aec_encode_enable_offsets(&mut strm), 0);
            assert_eq!(aec_encode_get_offsets(&mut strm, ptr::null_mut(), 0), -4);
            assert_eq!(aec_encode_get_offsets(&mut strm, ptr::null_mut(), 1), -4);
            let input = [1u8; 16];
            strm.next_in = input.as_ptr();
            strm.avail_in = input.len();
            strm.next_out = ptr::null_mut();
            strm.avail_out = 0;
            assert_eq!(aec_encode(&mut strm, 1), 0);
            assert_eq!(aec_encode_end(&mut strm), -2);

            let mut dstrm = zeroed_stream();
            assert_eq!(aec_decode_init(&mut dstrm), 0);
            assert_eq!(aec_decode_count_offsets(&mut dstrm, ptr::null_mut()), -5);
            cnt = 99;
            assert_eq!(aec_decode_count_offsets(&mut dstrm, &mut cnt), -5);
            assert_eq!(cnt, 0);
            assert_eq!(aec_decode_get_offsets(&mut dstrm, ptr::null_mut(), 0), -5);
            assert_eq!(aec_decode_enable_offsets(&mut dstrm), 0);
            assert_eq!(aec_decode_get_offsets(&mut dstrm, ptr::null_mut(), 0), -4);
            assert_eq!(aec_decode_get_offsets(&mut dstrm, ptr::null_mut(), 1), -4);
            assert_eq!(aec_buffer_seek(&mut dstrm, 100), -4);
            dstrm.avail_out = 0;
            assert_eq!(aec_decode_range(&mut dstrm, ptr::null(), 0, 0, 1), -4);
            dstrm.avail_out = usize::MAX;
            assert_eq!(
                aec_decode_range(&mut dstrm, ptr::null(), 0, 0, isize::MAX as usize + 1),
                -3
            );
            dstrm.avail_out = 10;
            dstrm.next_out = ptr::null_mut();
            assert_eq!(aec_decode_range(&mut dstrm, ptr::null(), 0, 0, 4), -4);
            let mut out = [0u8; 8];
            dstrm.next_out = out.as_mut_ptr();
            dstrm.avail_out = out.len();
            assert_eq!(aec_decode_range(&mut dstrm, ptr::null(), 0, 0, 4), -3);
            assert_eq!(aec_decode_end(&mut dstrm), 0);

            // Corrupt input via streaming aec_decode (covers error return in aec_decode)
            let mut corrupt_strm = zeroed_stream();
            let corrupt_in = [0x40u8; 32];
            let mut corrupt_out = [0u8; 8];
            corrupt_strm.next_in = corrupt_in.as_ptr();
            corrupt_strm.avail_in = corrupt_in.len();
            corrupt_strm.next_out = corrupt_out.as_mut_ptr();
            corrupt_strm.avail_out = corrupt_out.len();
            corrupt_strm.flags = 0;
            assert_eq!(aec_decode_init(&mut corrupt_strm), 0);
            assert_eq!(aec_decode(&mut corrupt_strm, 1), -3);
            assert_eq!(aec_decode_end(&mut corrupt_strm), 0);
        }
    }
}
