use crate::decode::buffer_decode;
use crate::encode::Encoder;
use crate::error::{AecError, Flush, SzError};
use crate::params::{Params, AEC_DATA_MSB, AEC_DATA_PREPROCESS, AEC_NOT_ENFORCE};

pub const SZ_ALLOW_K13_OPTION_MASK: i32 = 1;
pub const SZ_CHIP_OPTION_MASK: i32 = 2;
pub const SZ_EC_OPTION_MASK: i32 = 4;
pub const SZ_LSB_OPTION_MASK: i32 = 8;
pub const SZ_MSB_OPTION_MASK: i32 = 16;
pub const SZ_NN_OPTION_MASK: i32 = 32;
pub const SZ_RAW_OPTION_MASK: i32 = 128;

pub const SZ_MAX_PIXELS_PER_BLOCK: i32 = 32;
pub const SZ_MAX_BLOCKS_PER_SCANLINE: i32 = 128;
pub const SZ_MAX_PIXELS_PER_SCANLINE: i32 = SZ_MAX_BLOCKS_PER_SCANLINE * SZ_MAX_PIXELS_PER_BLOCK;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SzParams {
    pub options_mask: i32,
    pub bits_per_pixel: i32,
    pub pixels_per_block: i32,
    pub pixels_per_scanline: i32,
}

impl SzParams {
    pub fn new(
        options_mask: i32,
        bits_per_pixel: i32,
        pixels_per_block: i32,
        pixels_per_scanline: i32,
    ) -> Self {
        Self {
            options_mask,
            bits_per_pixel,
            pixels_per_block,
            pixels_per_scanline,
        }
    }
}

pub fn sz_encoder_enabled() -> bool {
    true
}

fn convert_options(sz_opts: i32) -> u32 {
    let mut opts = 0u32;
    if (sz_opts & SZ_MSB_OPTION_MASK) != 0 {
        opts |= AEC_DATA_MSB;
    }
    if (sz_opts & SZ_NN_OPTION_MASK) != 0 {
        opts |= AEC_DATA_PREPROCESS;
    }
    opts
}

fn bits_to_bytes(bit_length: u32) -> usize {
    if bit_length > 16 {
        4
    } else if bit_length > 8 {
        2
    } else {
        1
    }
}

fn check_params(param: &SzParams) -> Result<(), SzError> {
    if param.pixels_per_scanline <= 0
        || param.pixels_per_scanline > SZ_MAX_PIXELS_PER_SCANLINE
        || param.pixels_per_block <= 0
        || (param.pixels_per_block & 1) != 0
        || param.bits_per_pixel <= 0
        || (param.bits_per_pixel > 32 && param.bits_per_pixel != 64)
    {
        return Err(SzError::ParamError);
    }
    Ok(())
}

fn interleave_buffer(src: &[u8], wordsize: usize) -> Vec<u8> {
    let mut dest = vec![0u8; src.len()];
    let count = src.len() / wordsize;
    for i in 0..count {
        for j in 0..wordsize {
            dest[j * count + i] = src[i * wordsize + j];
        }
    }
    dest
}

fn deinterleave_buffer(dest: &mut [u8], src: &[u8], wordsize: usize) {
    let count = dest.len() / wordsize;
    for i in 0..count {
        for j in 0..wordsize {
            dest[i * wordsize + j] = src[j * count + i];
        }
    }
}

fn add_padding(
    src: &[u8],
    line_size: usize,
    padded_line_size: usize,
    pixel_size: usize,
    pp: bool,
) -> Vec<u8> {
    let scanlines = src.len().div_ceil(line_size);
    let mut dest = vec![0u8; padded_line_size * scanlines];
    let mut out_offset = 0usize;

    for chunk in src.chunks(line_size) {
        dest[out_offset..out_offset + chunk.len()].copy_from_slice(chunk);
        out_offset += chunk.len();
        let pad_bytes = padded_line_size - chunk.len();
        if pp {
            let pad_pixel = &chunk[chunk.len() - pixel_size..];
            for slot in dest[out_offset..out_offset + pad_bytes].chunks_exact_mut(pixel_size) {
                slot.copy_from_slice(pad_pixel);
            }
        }
        out_offset += pad_bytes;
    }

    dest
}

fn remove_padding(buf: &mut [u8], line_size: usize, padded_line_size: usize) {
    let mut dst_i = line_size;
    let mut src_j = padded_line_size;
    while src_j < buf.len() {
        let copy_len = line_size.min(buf.len() - src_j);
        buf.copy_within(src_j..src_j + copy_len, dst_i);
        dst_i += line_size;
        src_j += padded_line_size;
    }
}

pub fn sz_compress(
    dest: &mut [u8],
    source: &[u8],
    param: &SzParams,
) -> Result<usize, (SzError, usize)> {
    check_params(param).map_err(|e| (e, 0usize))?;

    let block_size = param.pixels_per_block as u32;
    let pps = param.pixels_per_scanline as usize;
    let ppb = param.pixels_per_block as usize;
    let rsi = pps.div_ceil(ppb) as u32;
    let flags = AEC_NOT_ENFORCE | convert_options(param.options_mask);
    let interleave = param.bits_per_pixel == 32 || param.bits_per_pixel == 64;
    let bits_per_sample = if interleave {
        8
    } else {
        param.bits_per_pixel as u32
    };
    let pixel_size = bits_to_bytes(bits_per_sample);

    if !source.len().is_multiple_of(pixel_size) {
        return Err((SzError::ParamError, 0));
    }

    let aec_params = Params::new(bits_per_sample, block_size, rsi, flags);
    let mut enc = Encoder::new(aec_params).map_err(|_| (SzError::ParamError, 0usize))?;

    let interleaved;
    let buf: &[u8] = if interleave {
        interleaved = interleave_buffer(source, (param.bits_per_pixel / 8) as usize);
        &interleaved
    } else {
        source
    };

    let line_size = pps * pixel_size;
    let padded_line_size = (rsi as usize) * ppb * pixel_size;
    let padbuf = add_padding(
        buf,
        line_size,
        padded_line_size,
        pixel_size,
        (flags & AEC_DATA_PREPROCESS) != 0,
    );

    let (_, out_len) = enc.encode(&padbuf, dest, Flush::Flush);
    enc.finish().map_err(|_| (SzError::OutBuffFull, out_len))?;
    Ok(out_len)
}

pub fn sz_decompress(dest: &mut [u8], source: &[u8], param: &SzParams) -> Result<usize, SzError> {
    check_params(param)?;

    let block_size = param.pixels_per_block as u32;
    let pps = param.pixels_per_scanline as usize;
    let ppb = param.pixels_per_block as usize;
    let rsi = pps.div_ceil(ppb) as u32;
    let flags = convert_options(param.options_mask);

    let pad_scanline = !pps.is_multiple_of(ppb);
    let deinterleave = param.bits_per_pixel == 32 || param.bits_per_pixel == 64;
    let extra_buffer = pad_scanline || deinterleave;

    let bits_per_sample = if deinterleave {
        8
    } else {
        param.bits_per_pixel as u32
    };
    let pixel_size = bits_to_bytes(bits_per_sample);
    let aec_params = Params::new(bits_per_sample, block_size, rsi, flags);

    if extra_buffer {
        let buf_size = if pad_scanline {
            let scanlines = (dest.len() / pixel_size).div_ceil(pps);
            (rsi as usize) * ppb * pixel_size * scanlines
        } else {
            dest.len()
        };
        let mut buf = vec![0u8; buf_size];
        let decoded = buffer_decode(aec_params, source, &mut buf).map_err(map_decode_err)?;

        let total_out = if pad_scanline {
            let line_size = pps * pixel_size;
            let padded_line_size = (rsi as usize) * ppb * pixel_size;
            remove_padding(&mut buf[..decoded], line_size, padded_line_size);
            (decoded / padded_line_size) * line_size + (decoded % padded_line_size).min(line_size)
        } else {
            decoded
        };

        let final_len = total_out.min(dest.len());
        if deinterleave {
            deinterleave_buffer(
                &mut dest[..final_len],
                &buf[..final_len],
                (param.bits_per_pixel / 8) as usize,
            );
        } else {
            dest[..final_len].copy_from_slice(&buf[..final_len]);
        }
        Ok(final_len)
    } else {
        let decoded = buffer_decode(aec_params, source, dest).map_err(map_decode_err)?;
        Ok(decoded.min(dest.len()))
    }
}

fn map_decode_err(err: AecError) -> SzError {
    match err {
        AecError::ConfError => SzError::ParamError,
        AecError::MemError => SzError::MemError,
        _ => SzError::DataError,
    }
}
