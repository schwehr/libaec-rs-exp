#![forbid(unsafe_code)]

pub mod cli;
pub mod decode;
pub mod encode;
pub mod error;
pub mod params;
pub mod sz;

pub use decode::{buffer_decode, DecodeOutcome, Decoder};
pub use encode::{buffer_encode, Encoder};
pub use error::{
    AecError, Flush, SzError, AEC_CONF_ERROR, AEC_DATA_ERROR, AEC_MEM_ERROR, AEC_OK,
    AEC_RSI_OFFSETS_ERROR, AEC_STREAM_ERROR, SZ_MEM_ERROR, SZ_NO_ENCODER_ERROR, SZ_OK,
    SZ_OUTBUFF_FULL, SZ_PARAM_ERROR,
};
pub use params::{
    Params, AEC_DATA_3BYTE, AEC_DATA_MSB, AEC_DATA_PREPROCESS, AEC_DATA_SIGNED, AEC_NOT_ENFORCE,
    AEC_PAD_RSI, AEC_RESTRICTED,
};
pub use sz::{
    sz_compress, sz_decompress, sz_encoder_enabled, SzParams, SZ_ALLOW_K13_OPTION_MASK,
    SZ_CHIP_OPTION_MASK, SZ_EC_OPTION_MASK, SZ_LSB_OPTION_MASK, SZ_MAX_BLOCKS_PER_SCANLINE,
    SZ_MAX_PIXELS_PER_BLOCK, SZ_MAX_PIXELS_PER_SCANLINE, SZ_MSB_OPTION_MASK, SZ_NN_OPTION_MASK,
    SZ_RAW_OPTION_MASK,
};
