use crate::error::AecError;

pub const AEC_DATA_SIGNED: u32 = 1;
pub const AEC_DATA_3BYTE: u32 = 2;
pub const AEC_DATA_MSB: u32 = 4;
pub const AEC_DATA_PREPROCESS: u32 = 8;
pub const AEC_RESTRICTED: u32 = 16;
pub const AEC_PAD_RSI: u32 = 32;
pub const AEC_NOT_ENFORCE: u32 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Params {
    pub bits_per_sample: u32,
    pub block_size: u32,
    pub rsi: u32,
    pub flags: u32,
}

impl Params {
    pub fn new(bits_per_sample: u32, block_size: u32, rsi: u32, flags: u32) -> Self {
        Self {
            bits_per_sample,
            block_size,
            rsi,
            flags,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SampleFormat {
    U8,
    Lsb16,
    Msb16,
    Lsb24,
    Msb24,
    Lsb32,
    Msb32,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ValidatedParams {
    pub bits_per_sample: u32,
    pub block_size: usize,
    pub rsi: usize,
    pub flags: u32,
    pub id_len: u32,
    pub bytes_per_sample: usize,
    pub kmax: usize,
    pub xmin: u32,
    pub xmax: u32,
    pub sample_format: SampleFormat,
}

impl ValidatedParams {
    pub fn validate(params: Params, is_encoder: bool) -> Result<Self, AecError> {
        if params.bits_per_sample == 0
            || params.bits_per_sample > 32
            || params.rsi == 0
            || params.rsi > 4096
        {
            return Err(AecError::ConfError);
        }

        if is_encoder && (params.flags & AEC_NOT_ENFORCE) == 0 {
            if !matches!(params.block_size, 8 | 16 | 32 | 64) {
                return Err(AecError::ConfError);
            }
        } else if params.block_size == 0 || params.block_size > 256 || (params.block_size & 1) != 0
        {
            return Err(AecError::ConfError);
        }

        let msb = (params.flags & AEC_DATA_MSB) != 0;
        let three_byte = (params.flags & AEC_DATA_3BYTE) != 0;

        let (id_len, bytes_per_sample, sample_format) = if params.bits_per_sample > 16 {
            if params.bits_per_sample <= 24 && three_byte {
                (
                    5,
                    3,
                    if msb {
                        SampleFormat::Msb24
                    } else {
                        SampleFormat::Lsb24
                    },
                )
            } else {
                (
                    5,
                    4,
                    if msb {
                        SampleFormat::Msb32
                    } else {
                        SampleFormat::Lsb32
                    },
                )
            }
        } else if params.bits_per_sample > 8 {
            (
                4,
                2,
                if msb {
                    SampleFormat::Msb16
                } else {
                    SampleFormat::Lsb16
                },
            )
        } else {
            let id_len = if (params.flags & AEC_RESTRICTED) != 0 {
                if params.bits_per_sample <= 2 {
                    1
                } else if params.bits_per_sample <= 4 {
                    2
                } else {
                    return Err(AecError::ConfError);
                }
            } else {
                3
            };
            (id_len, 1, SampleFormat::U8)
        };

        let (xmin, xmax) = if (params.flags & AEC_DATA_SIGNED) != 0 {
            let xmax = ((1u64 << (params.bits_per_sample - 1)) - 1) as u32;
            (!xmax, xmax)
        } else {
            let xmax = ((1u64 << params.bits_per_sample) - 1) as u32;
            (0, xmax)
        };

        let kmax = if id_len > 1 {
            (1usize << id_len) - 3
        } else {
            0
        };

        Ok(Self {
            bits_per_sample: params.bits_per_sample,
            block_size: params.block_size as usize,
            rsi: params.rsi as usize,
            flags: params.flags,
            id_len,
            bytes_per_sample,
            kmax,
            xmin,
            xmax,
            sample_format,
        })
    }

    pub fn preprocess(self) -> bool {
        (self.flags & AEC_DATA_PREPROCESS) != 0
    }

    pub fn signed(self) -> bool {
        (self.flags & AEC_DATA_SIGNED) != 0
    }
}
