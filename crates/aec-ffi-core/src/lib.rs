#![allow(non_camel_case_types)]
#![allow(clippy::missing_safety_doc)]

use std::ffi::{c_char, c_int, c_uint, c_void};
use std::ptr;
use std::slice;

use libaec_rs::{
    sz_compress, sz_decompress, sz_encoder_enabled, Decoder, Encoder, Flush, Params, SzError,
    SzParams, AEC_DATA_ERROR, AEC_MEM_ERROR, AEC_OK, AEC_RSI_OFFSETS_ERROR, AEC_STREAM_ERROR,
    SZ_OK, SZ_PARAM_ERROR,
};

#[repr(C)]
pub struct internal_state {
    _private: [u8; 0],
}

#[repr(C)]
pub struct aec_stream {
    pub next_in: *const u8,
    pub avail_in: usize,
    pub total_in: usize,
    pub next_out: *mut u8,
    pub avail_out: usize,
    pub total_out: usize,
    pub bits_per_sample: c_uint,
    pub block_size: c_uint,
    pub rsi: c_uint,
    pub flags: c_uint,
    pub state: *mut internal_state,
}

#[repr(C)]
pub struct SZ_com_t {
    pub options_mask: c_int,
    pub bits_per_pixel: c_int,
    pub pixels_per_block: c_int,
    pub pixels_per_scanline: c_int,
}

unsafe fn slice_in<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
    if len == 0 || ptr.is_null() {
        &[]
    } else {
        slice::from_raw_parts(ptr, len)
    }
}

unsafe fn slice_out<'a>(ptr: *mut u8, len: usize) -> &'a mut [u8] {
    if len == 0 || ptr.is_null() {
        &mut []
    } else {
        slice::from_raw_parts_mut(ptr, len)
    }
}

pub unsafe fn aec_encode_init(strm: *mut aec_stream) -> c_int {
    if strm.is_null() {
        return AEC_STREAM_ERROR;
    }
    let s = &mut *strm;
    let params = Params::new(s.bits_per_sample, s.block_size, s.rsi, s.flags);
    match Encoder::new(params) {
        Ok(enc) => {
            s.state = Box::into_raw(Box::new(enc)).cast::<internal_state>();
            s.total_in = 0;
            s.total_out = 0;
            AEC_OK
        }
        Err(err) => err.to_code(),
    }
}

pub unsafe fn aec_encode_enable_offsets(strm: *mut aec_stream) -> c_int {
    if strm.is_null() || (*strm).state.is_null() {
        return AEC_STREAM_ERROR;
    }
    let enc = &mut *((*strm).state.cast::<Encoder>());
    match enc.enable_offsets() {
        Ok(()) => AEC_OK,
        Err(err) => err.to_code(),
    }
}

pub unsafe fn aec_encode_count_offsets(
    strm: *mut aec_stream,
    rsi_offsets_count: *mut usize,
) -> c_int {
    if strm.is_null() || (*strm).state.is_null() {
        return AEC_STREAM_ERROR;
    }
    if rsi_offsets_count.is_null() {
        return AEC_RSI_OFFSETS_ERROR;
    }
    let enc = &*((*strm).state.cast::<Encoder>());
    match enc.offsets() {
        Ok(offsets) => {
            *rsi_offsets_count = offsets.len();
            AEC_OK
        }
        Err(err) => {
            *rsi_offsets_count = 0;
            err.to_code()
        }
    }
}

pub unsafe fn aec_encode_get_offsets(
    strm: *mut aec_stream,
    rsi_offsets: *mut usize,
    rsi_offsets_count: usize,
) -> c_int {
    if strm.is_null() || (*strm).state.is_null() {
        return AEC_STREAM_ERROR;
    }
    let enc = &*((*strm).state.cast::<Encoder>());
    match enc.offsets() {
        Ok(offsets) => {
            if rsi_offsets_count < offsets.len() || rsi_offsets.is_null() {
                return AEC_MEM_ERROR;
            }
            ptr::copy_nonoverlapping(offsets.as_ptr(), rsi_offsets, offsets.len());
            AEC_OK
        }
        Err(err) => err.to_code(),
    }
}

pub unsafe fn aec_encode(strm: *mut aec_stream, flush: c_int) -> c_int {
    if strm.is_null() || (*strm).state.is_null() {
        return AEC_STREAM_ERROR;
    }
    let s = &mut *strm;
    let enc = &mut *(s.state.cast::<Encoder>());
    let in_buf = slice_in(s.next_in, s.avail_in);
    let out_buf = slice_out(s.next_out, s.avail_out);
    let flush_mode = if flush == Flush::Flush as c_int {
        Flush::Flush
    } else {
        Flush::NoFlush
    };

    let (consumed, produced) = enc.encode(in_buf, out_buf, flush_mode);
    if consumed > 0 && !s.next_in.is_null() {
        s.next_in = s.next_in.add(consumed);
    }
    s.avail_in -= consumed;
    s.total_in = s.total_in.wrapping_add(consumed);

    if produced > 0 && !s.next_out.is_null() {
        s.next_out = s.next_out.add(produced);
    }
    s.avail_out -= produced;
    s.total_out = s.total_out.wrapping_add(produced);

    AEC_OK
}

pub unsafe fn aec_encode_end(strm: *mut aec_stream) -> c_int {
    if strm.is_null() || (*strm).state.is_null() {
        return AEC_STREAM_ERROR;
    }
    let enc = Box::from_raw((*strm).state.cast::<Encoder>());
    (*strm).state = ptr::null_mut();
    match enc.finish() {
        Ok(()) => AEC_OK,
        Err(err) => err.to_code(),
    }
}

pub unsafe fn aec_buffer_encode(strm: *mut aec_stream) -> c_int {
    let status = aec_encode_init(strm);
    if status != AEC_OK {
        return status;
    }
    aec_encode(strm, Flush::Flush as c_int);
    aec_encode_end(strm)
}

pub unsafe fn aec_decode_init(strm: *mut aec_stream) -> c_int {
    if strm.is_null() {
        return AEC_STREAM_ERROR;
    }
    let s = &mut *strm;
    let params = Params::new(s.bits_per_sample, s.block_size, s.rsi, s.flags);
    match Decoder::new(params) {
        Ok(dec) => {
            s.state = Box::into_raw(Box::new(dec)).cast::<internal_state>();
            s.total_in = 0;
            s.total_out = 0;
            AEC_OK
        }
        Err(err) => err.to_code(),
    }
}

pub unsafe fn aec_decode_enable_offsets(strm: *mut aec_stream) -> c_int {
    if strm.is_null() || (*strm).state.is_null() {
        return AEC_STREAM_ERROR;
    }
    let dec = &mut *((*strm).state.cast::<Decoder>());
    match dec.enable_offsets() {
        Ok(()) => AEC_OK,
        Err(err) => err.to_code(),
    }
}

pub unsafe fn aec_decode_count_offsets(
    strm: *mut aec_stream,
    rsi_offsets_count: *mut usize,
) -> c_int {
    if strm.is_null() || (*strm).state.is_null() {
        return AEC_STREAM_ERROR;
    }
    if rsi_offsets_count.is_null() {
        return AEC_RSI_OFFSETS_ERROR;
    }
    let dec = &*((*strm).state.cast::<Decoder>());
    match dec.offsets() {
        Ok(offsets) => {
            *rsi_offsets_count = offsets.len();
            AEC_OK
        }
        Err(err) => {
            *rsi_offsets_count = 0;
            err.to_code()
        }
    }
}

pub unsafe fn aec_decode_get_offsets(
    strm: *mut aec_stream,
    rsi_offsets: *mut usize,
    rsi_offsets_count: usize,
) -> c_int {
    if strm.is_null() || (*strm).state.is_null() {
        return AEC_STREAM_ERROR;
    }
    let dec = &*((*strm).state.cast::<Decoder>());
    match dec.offsets() {
        Ok(offsets) => {
            if rsi_offsets_count < offsets.len() || rsi_offsets.is_null() {
                return AEC_MEM_ERROR;
            }
            ptr::copy_nonoverlapping(offsets.as_ptr(), rsi_offsets, offsets.len());
            AEC_OK
        }
        Err(err) => err.to_code(),
    }
}

pub unsafe fn aec_buffer_seek(strm: *mut aec_stream, offset: usize) -> c_int {
    if strm.is_null() || (*strm).state.is_null() {
        return AEC_STREAM_ERROR;
    }
    let s = &mut *strm;
    let dec = &mut *(s.state.cast::<Decoder>());
    let in_buf = slice_in(s.next_in, s.avail_in);
    match dec.seek(in_buf, offset) {
        Ok(consumed) => {
            if consumed > 0 && !s.next_in.is_null() {
                s.next_in = s.next_in.add(consumed);
            }
            s.avail_in -= consumed;
            AEC_OK
        }
        Err(err) => err.to_code(),
    }
}

pub unsafe fn aec_decode(strm: *mut aec_stream, flush: c_int) -> c_int {
    if strm.is_null() || (*strm).state.is_null() {
        return AEC_STREAM_ERROR;
    }
    let s = &mut *strm;
    let dec = &mut *(s.state.cast::<Decoder>());
    let in_buf = slice_in(s.next_in, s.avail_in);
    let out_buf = slice_out(s.next_out, s.avail_out);
    let flush_mode = if flush == Flush::Flush as c_int {
        Flush::Flush
    } else {
        Flush::NoFlush
    };

    let outcome = dec.decode(in_buf, out_buf, flush_mode);
    if outcome.consumed > 0 && !s.next_in.is_null() {
        s.next_in = s.next_in.add(outcome.consumed);
    }
    s.avail_in -= outcome.consumed;
    s.total_in = s.total_in.wrapping_add(outcome.consumed);

    if outcome.produced > 0 && !s.next_out.is_null() {
        s.next_out = s.next_out.add(outcome.produced);
    }
    s.avail_out -= outcome.produced;
    s.total_out = s.total_out.wrapping_add(outcome.produced);

    match outcome.status {
        Ok(()) => AEC_OK,
        Err(err) => err.to_code(),
    }
}

pub unsafe fn aec_decode_range(
    strm: *mut aec_stream,
    rsi_offsets: *const usize,
    rsi_offsets_count: usize,
    pos: usize,
    size: usize,
) -> c_int {
    if strm.is_null() || (*strm).state.is_null() {
        return AEC_STREAM_ERROR;
    }
    let s = &mut *strm;
    if s.avail_out < size {
        return AEC_MEM_ERROR;
    }
    if size > isize::MAX as usize {
        return AEC_DATA_ERROR;
    }
    if size > 0 && s.next_out.is_null() {
        return AEC_MEM_ERROR;
    }
    let dec = &mut *(s.state.cast::<Decoder>());
    let in_buf = slice_in(s.next_in, s.avail_in);
    let out_buf = slice_out(s.next_out, size);
    let offsets = if rsi_offsets_count == 0 || rsi_offsets.is_null() {
        &[]
    } else {
        slice::from_raw_parts(rsi_offsets, rsi_offsets_count)
    };

    match dec.decode_range(in_buf, offsets, pos, out_buf) {
        Ok(written) => {
            if written > 0 {
                s.next_out = s.next_out.add(written);
            }
            s.avail_out -= written;
            s.total_out = s.total_out.wrapping_add(written);
            AEC_OK
        }
        Err(err) => err.to_code(),
    }
}

pub unsafe fn aec_decode_end(strm: *mut aec_stream) -> c_int {
    if strm.is_null() || (*strm).state.is_null() {
        return AEC_STREAM_ERROR;
    }
    let dec = Box::from_raw((*strm).state.cast::<Decoder>());
    (*strm).state = ptr::null_mut();
    drop(dec);
    AEC_OK
}

pub unsafe fn aec_buffer_decode(strm: *mut aec_stream) -> c_int {
    let status = aec_decode_init(strm);
    if status != AEC_OK {
        return status;
    }
    let status = aec_decode(strm, Flush::Flush as c_int);
    aec_decode_end(strm);
    status
}

pub unsafe fn sz_buff_to_buff_compress(
    dest: *mut c_void,
    dest_len: *mut usize,
    source: *const c_void,
    source_len: usize,
    param: *mut SZ_com_t,
) -> c_int {
    if dest_len.is_null() || param.is_null() {
        return SZ_PARAM_ERROR;
    }
    let p = &*param;
    let sz_param = SzParams::new(
        p.options_mask,
        p.bits_per_pixel,
        p.pixels_per_block,
        p.pixels_per_scanline,
    );
    let dest_buf = slice_out(dest.cast::<u8>(), *dest_len);
    let src_buf = slice_in(source.cast::<u8>(), source_len);

    match sz_compress(dest_buf, src_buf, &sz_param) {
        Ok(out_len) => {
            *dest_len = out_len;
            SZ_OK
        }
        Err((err, out_len)) => {
            if !matches!(err, SzError::ParamError) {
                *dest_len = out_len;
            }
            err.to_code()
        }
    }
}

pub unsafe fn sz_buff_to_buff_decompress(
    dest: *mut c_void,
    dest_len: *mut usize,
    source: *const c_void,
    source_len: usize,
    param: *mut SZ_com_t,
) -> c_int {
    if dest_len.is_null() || param.is_null() {
        return SZ_PARAM_ERROR;
    }
    let p = &*param;
    let sz_param = SzParams::new(
        p.options_mask,
        p.bits_per_pixel,
        p.pixels_per_block,
        p.pixels_per_scanline,
    );
    let dest_buf = slice_out(dest.cast::<u8>(), *dest_len);
    let src_buf = slice_in(source.cast::<u8>(), source_len);

    match sz_decompress(dest_buf, src_buf, &sz_param) {
        Ok(out_len) => {
            *dest_len = out_len;
            SZ_OK
        }
        Err(err) => err.to_code(),
    }
}

pub extern "C" fn sz_encoder_enabled_c() -> c_int {
    c_int::from(sz_encoder_enabled())
}

pub extern "C" fn sz_compress_probe_c() -> c_char {
    SZ_OK as c_char
}
