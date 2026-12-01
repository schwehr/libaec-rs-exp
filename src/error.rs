use std::fmt;

pub const AEC_OK: i32 = 0;
pub const AEC_CONF_ERROR: i32 = -1;
pub const AEC_STREAM_ERROR: i32 = -2;
pub const AEC_DATA_ERROR: i32 = -3;
pub const AEC_MEM_ERROR: i32 = -4;
pub const AEC_RSI_OFFSETS_ERROR: i32 = -5;

pub const SZ_OK: i32 = 0;
pub const SZ_OUTBUFF_FULL: i32 = 2;
pub const SZ_NO_ENCODER_ERROR: i32 = -1;
pub const SZ_PARAM_ERROR: i32 = AEC_CONF_ERROR;
pub const SZ_MEM_ERROR: i32 = AEC_MEM_ERROR;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flush {
    NoFlush = 0,
    Flush = 1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AecError {
    ConfError,
    StreamError,
    DataError,
    MemError,
    RsiOffsetsError,
}

impl AecError {
    pub fn to_code(self) -> i32 {
        match self {
            Self::ConfError => AEC_CONF_ERROR,
            Self::StreamError => AEC_STREAM_ERROR,
            Self::DataError => AEC_DATA_ERROR,
            Self::MemError => AEC_MEM_ERROR,
            Self::RsiOffsetsError => AEC_RSI_OFFSETS_ERROR,
        }
    }
}

impl fmt::Display for AecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ConfError => f.write_str("AEC configuration error"),
            Self::StreamError => f.write_str("AEC stream error"),
            Self::DataError => f.write_str("AEC data error"),
            Self::MemError => f.write_str("AEC memory or buffer error"),
            Self::RsiOffsetsError => f.write_str("AEC RSI offsets error"),
        }
    }
}

impl std::error::Error for AecError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SzError {
    ParamError,
    MemError,
    OutBuffFull,
    DataError,
}

impl SzError {
    pub fn to_code(self) -> i32 {
        match self {
            Self::ParamError => SZ_PARAM_ERROR,
            Self::MemError => SZ_MEM_ERROR,
            Self::OutBuffFull => SZ_OUTBUFF_FULL,
            Self::DataError => AEC_DATA_ERROR,
        }
    }
}

impl fmt::Display for SzError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ParamError => f.write_str("SZIP parameter error"),
            Self::MemError => f.write_str("SZIP memory or buffer error"),
            Self::OutBuffFull => f.write_str("SZIP output buffer full"),
            Self::DataError => f.write_str("SZIP data error"),
        }
    }
}

impl std::error::Error for SzError {}
