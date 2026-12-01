#![allow(clippy::missing_safety_doc)]

use std::ffi::{c_char, c_int, c_void};

pub use aec_ffi_core::{aec_stream, internal_state, SZ_com_t};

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

#[no_mangle]
pub unsafe extern "C" fn SZ_BufftoBuffCompress(
    dest: *mut c_void,
    dest_len: *mut usize,
    source: *const c_void,
    source_len: usize,
    param: *mut SZ_com_t,
) -> c_int {
    aec_ffi_core::sz_buff_to_buff_compress(dest, dest_len, source, source_len, param)
}

#[no_mangle]
pub unsafe extern "C" fn SZ_BufftoBuffDecompress(
    dest: *mut c_void,
    dest_len: *mut usize,
    source: *const c_void,
    source_len: usize,
    param: *mut SZ_com_t,
) -> c_int {
    aec_ffi_core::sz_buff_to_buff_decompress(dest, dest_len, source, source_len, param)
}

#[no_mangle]
pub extern "C" fn SZ_encoder_enabled() -> c_int {
    aec_ffi_core::sz_encoder_enabled_c()
}

#[no_mangle]
pub extern "C" fn SZ_Compress() -> c_char {
    aec_ffi_core::sz_compress_probe_c()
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
            flags: 8,
            state: ptr::null_mut(),
        }
    }

    #[test]
    fn sz_capi_exports_and_error_paths() {
        assert_eq!(SZ_encoder_enabled(), 1);
        assert_eq!(SZ_Compress(), 0);

        let src: Vec<u8> = (0..64u8).collect();
        let mut comp = vec![0u8; 256];
        let mut comp_len = comp.len();
        let mut param = SZ_com_t {
            options_mask: 32 | 16,
            bits_per_pixel: 8,
            pixels_per_block: 8,
            pixels_per_scanline: 16,
        };

        unsafe {
            assert_eq!(
                SZ_BufftoBuffCompress(
                    comp.as_mut_ptr().cast(),
                    &mut comp_len,
                    src.as_ptr().cast(),
                    src.len(),
                    &mut param,
                ),
                0
            );
            let mut dec = vec![0u8; src.len()];
            let mut dec_len = dec.len();
            assert_eq!(
                SZ_BufftoBuffDecompress(
                    dec.as_mut_ptr().cast(),
                    &mut dec_len,
                    comp.as_ptr().cast(),
                    comp_len,
                    &mut param,
                ),
                0
            );
            assert_eq!(dec_len, src.len());
            assert_eq!(dec, src);

            // Null and error paths
            assert_eq!(
                SZ_BufftoBuffCompress(ptr::null_mut(), ptr::null_mut(), ptr::null(), 0, &mut param),
                -1
            );
            assert_eq!(
                SZ_BufftoBuffCompress(
                    ptr::null_mut(),
                    &mut comp_len,
                    ptr::null(),
                    0,
                    ptr::null_mut()
                ),
                -1
            );
            assert_eq!(
                SZ_BufftoBuffDecompress(
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null(),
                    0,
                    &mut param
                ),
                -1
            );
            assert_eq!(
                SZ_BufftoBuffDecompress(
                    ptr::null_mut(),
                    &mut dec_len,
                    ptr::null(),
                    0,
                    ptr::null_mut()
                ),
                -1
            );

            // Output buffer full updates *destLen and returns SZ_OUTBUFF_FULL (2)
            let mut tiny_len = 2usize;
            let mut tiny = [0u8; 2];
            assert_eq!(
                SZ_BufftoBuffCompress(
                    tiny.as_mut_ptr().cast(),
                    &mut tiny_len,
                    src.as_ptr().cast(),
                    src.len(),
                    &mut param,
                ),
                2
            );
            assert_eq!(tiny_len, 2);

            // Invalid param does not update *destLen
            let mut bad_param = SZ_com_t {
                options_mask: 0,
                bits_per_pixel: -8,
                pixels_per_block: 8,
                pixels_per_scanline: 16,
            };
            let mut keep_len = 123usize;
            assert_eq!(
                SZ_BufftoBuffCompress(
                    comp.as_mut_ptr().cast(),
                    &mut keep_len,
                    src.as_ptr().cast(),
                    src.len(),
                    &mut bad_param,
                ),
                -1
            );
            assert_eq!(keep_len, 123);
            assert_eq!(
                SZ_BufftoBuffDecompress(
                    dec.as_mut_ptr().cast(),
                    &mut keep_len,
                    comp.as_ptr().cast(),
                    comp_len,
                    &mut bad_param,
                ),
                -1
            );
            assert_eq!(keep_len, 123);

            // Exercise all re-exported aec_* entrypoints in sz-capi as well
            let mut strm = zeroed_stream();
            strm.next_in = src.as_ptr();
            strm.avail_in = src.len();
            strm.next_out = comp.as_mut_ptr();
            strm.avail_out = comp.len();
            assert_eq!(aec_encode_init(&mut strm), 0);
            assert_eq!(aec_encode_enable_offsets(&mut strm), 0);
            assert_eq!(aec_encode(&mut strm, 1), 0);
            let mut cnt = 0usize;
            assert_eq!(aec_encode_count_offsets(&mut strm, &mut cnt), 0);
            let mut offs = vec![0usize; cnt];
            assert_eq!(aec_encode_get_offsets(&mut strm, offs.as_mut_ptr(), cnt), 0);
            assert_eq!(aec_encode_end(&mut strm), 0);
            let clen = strm.total_out;

            let mut dstrm = zeroed_stream();
            dstrm.next_in = comp.as_ptr();
            dstrm.avail_in = clen;
            dstrm.next_out = dec.as_mut_ptr();
            dstrm.avail_out = dec.len();
            assert_eq!(aec_decode_init(&mut dstrm), 0);
            assert_eq!(aec_decode_enable_offsets(&mut dstrm), 0);
            assert_eq!(aec_decode(&mut dstrm, 1), 0);
            let mut dcnt = 0usize;
            assert_eq!(aec_decode_count_offsets(&mut dstrm, &mut dcnt), 0);
            let mut doffs = vec![0usize; dcnt];
            assert_eq!(
                aec_decode_get_offsets(&mut dstrm, doffs.as_mut_ptr(), dcnt),
                0
            );
            dstrm.next_in = comp.as_ptr();
            dstrm.avail_in = clen;
            assert_eq!(aec_buffer_seek(&mut dstrm, 0), 0);
            let mut rout = [0u8; 8];
            dstrm.next_in = comp.as_ptr();
            dstrm.avail_in = clen;
            dstrm.next_out = rout.as_mut_ptr();
            dstrm.avail_out = rout.len();
            assert_eq!(aec_decode_range(&mut dstrm, doffs.as_ptr(), dcnt, 0, 8), 0);
            assert_eq!(aec_decode_end(&mut dstrm), 0);

            let mut bstrm = zeroed_stream();
            bstrm.next_in = src.as_ptr();
            bstrm.avail_in = src.len();
            bstrm.next_out = comp.as_mut_ptr();
            bstrm.avail_out = comp.len();
            assert_eq!(aec_buffer_encode(&mut bstrm), 0);

            let mut bdstrm = zeroed_stream();
            bdstrm.next_in = comp.as_ptr();
            bdstrm.avail_in = bstrm.total_out;
            bdstrm.next_out = dec.as_mut_ptr();
            bdstrm.avail_out = dec.len();
            assert_eq!(aec_buffer_decode(&mut bdstrm), 0);
        }
    }
}
