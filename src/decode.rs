use crate::error::{AecError, Flush};
use crate::params::{Params, SampleFormat, ValidatedParams, AEC_DATA_SIGNED, AEC_PAD_RSI};

const ROS: u32 = 5;
const SE_TABLE_SIZE: usize = 90;

const SE_TABLE: [(i32, i32); SE_TABLE_SIZE + 1] = [
    (0, 0),
    (1, 1),
    (1, 1),
    (2, 3),
    (2, 3),
    (2, 3),
    (3, 6),
    (3, 6),
    (3, 6),
    (3, 6),
    (4, 10),
    (4, 10),
    (4, 10),
    (4, 10),
    (4, 10),
    (5, 15),
    (5, 15),
    (5, 15),
    (5, 15),
    (5, 15),
    (5, 15),
    (6, 21),
    (6, 21),
    (6, 21),
    (6, 21),
    (6, 21),
    (6, 21),
    (6, 21),
    (7, 28),
    (7, 28),
    (7, 28),
    (7, 28),
    (7, 28),
    (7, 28),
    (7, 28),
    (7, 28),
    (8, 36),
    (8, 36),
    (8, 36),
    (8, 36),
    (8, 36),
    (8, 36),
    (8, 36),
    (8, 36),
    (8, 36),
    (9, 45),
    (9, 45),
    (9, 45),
    (9, 45),
    (9, 45),
    (9, 45),
    (9, 45),
    (9, 45),
    (9, 45),
    (9, 45),
    (10, 55),
    (10, 55),
    (10, 55),
    (10, 55),
    (10, 55),
    (10, 55),
    (10, 55),
    (10, 55),
    (10, 55),
    (10, 55),
    (10, 55),
    (11, 66),
    (11, 66),
    (11, 66),
    (11, 66),
    (11, 66),
    (11, 66),
    (11, 66),
    (11, 66),
    (11, 66),
    (11, 66),
    (11, 66),
    (11, 66),
    (12, 78),
    (12, 78),
    (12, 78),
    (12, 78),
    (12, 78),
    (12, 78),
    (12, 78),
    (12, 78),
    (12, 78),
    (12, 78),
    (12, 78),
    (12, 78),
    (12, 78),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecodeOutcome {
    pub consumed: usize,
    pub produced: usize,
    pub status: Result<(), AecError>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DecodeMode {
    Id,
    NextCds,
    LowEntropy,
    LowEntropyRef,
    ZeroBlock,
    ZeroOutput,
    Se,
    SeDecode,
    Split,
    SplitFs,
    SplitOutput,
    Uncomp,
    UncompCopy,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Continue,
    Exit,
    Error,
}

pub struct Decoder {
    params: ValidatedParams,
    in_blklen: usize,
    out_blklen: usize,
    rsi_size: usize,
    rsi_buffer: Vec<u32>,
    rsip: usize,
    flush_start: usize,
    last_out: u32,
    pp: bool,
    ref_present: bool,
    encoded_block_size: usize,
    sample_counter: usize,
    id: usize,
    acc: u64,
    bitp: usize,
    fs: u32,
    mode: DecodeMode,
    offsets: Option<Vec<usize>>,
    total_in: usize,
    total_out: usize,
}

impl Decoder {
    pub fn new(params: Params) -> Result<Self, AecError> {
        let validated = ValidatedParams::validate(params, false)?;
        let in_blklen = (validated.block_size * validated.bits_per_sample as usize
            + validated.id_len as usize)
            / 8
            + 16;
        let out_blklen = validated.block_size * validated.bytes_per_sample;
        let rsi_size = validated.rsi * validated.block_size;
        let pp = validated.preprocess();
        let (ref_present, encoded_block_size) = if pp {
            (true, validated.block_size - 1)
        } else {
            (false, validated.block_size)
        };

        Ok(Self {
            params: validated,
            in_blklen,
            out_blklen,
            rsi_size,
            rsi_buffer: vec![0u32; rsi_size],
            rsip: 0,
            flush_start: 0,
            last_out: 0,
            pp,
            ref_present,
            encoded_block_size,
            sample_counter: 0,
            id: 0,
            acc: 0,
            bitp: 0,
            fs: 0,
            mode: DecodeMode::Id,
            offsets: None,
            total_in: 0,
            total_out: 0,
        })
    }

    pub fn enable_offsets(&mut self) -> Result<(), AecError> {
        if self.offsets.is_some() {
            return Err(AecError::RsiOffsetsError);
        }
        self.offsets = Some(vec![0]);
        Ok(())
    }

    pub fn offsets(&self) -> Result<&[usize], AecError> {
        self.offsets.as_deref().ok_or(AecError::RsiOffsetsError)
    }

    pub fn total_in(&self) -> usize {
        self.total_in
    }

    pub fn total_out(&self) -> usize {
        self.total_out
    }

    pub fn seek(&mut self, input: &[u8], bit_offset: usize) -> Result<usize, AecError> {
        let byte_offset = bit_offset / 8;
        let rem_bits = bit_offset % 8;
        if input.len() < byte_offset {
            return Err(AecError::MemError);
        }
        if rem_bits > 0 {
            if input.len() - byte_offset < 1 {
                return Err(AecError::MemError);
            }
            self.acc = u64::from(input[byte_offset]);
            self.bitp = 8 - rem_bits;
            Ok(byte_offset + 1)
        } else {
            Ok(byte_offset)
        }
    }

    pub fn decode(&mut self, input: &[u8], output: &mut [u8], _flush: Flush) -> DecodeOutcome {
        let mut in_pos = 0usize;
        let mut out_pos = 0usize;
        let mut avail_out = output.len();

        let step = loop {
            let s = self.step(input, &mut in_pos, output, &mut out_pos, &mut avail_out);
            if s != Step::Continue {
                break s;
            }
        };

        if step == Step::Error {
            self.mode = DecodeMode::Error;
            return DecodeOutcome {
                consumed: 0,
                produced: 0,
                status: Err(AecError::DataError),
            };
        }

        self.flush_output(output, &mut out_pos);
        self.total_in += in_pos;
        self.total_out += out_pos;

        if avail_out > 0 && avail_out < self.params.bytes_per_sample {
            DecodeOutcome {
                consumed: in_pos,
                produced: out_pos,
                status: Err(AecError::MemError),
            }
        } else {
            DecodeOutcome {
                consumed: in_pos,
                produced: out_pos,
                status: Ok(()),
            }
        }
    }

    pub fn decode_range(
        &mut self,
        input: &[u8],
        rsi_offsets: &[usize],
        pos: usize,
        output: &mut [u8],
    ) -> Result<usize, AecError> {
        let size = output.len();
        let bps_bytes = self.params.bytes_per_sample;
        let rsi_byte_size = self.rsi_size * bps_bytes;
        let rem = pos % rsi_byte_size;

        let rsi_n = pos / rsi_byte_size;
        let &bit_offset = rsi_offsets.get(rsi_n).ok_or(AecError::DataError)?;

        let mut tmp_len = size + rem + 1;
        tmp_len += bps_bytes - (tmp_len % bps_bytes);
        let mut out_tmp = vec![0u8; tmp_len];

        self.reset_state_for_range();
        let skip = self.seek(input, bit_offset)?;
        let saved_offsets = self.offsets.take();
        let saved_total_in = self.total_in;
        let saved_total_out = self.total_out;
        let outcome = self.decode(&input[skip..], &mut out_tmp, Flush::Flush);
        self.offsets = saved_offsets;
        self.total_in = saved_total_in;
        if let Err(err) = outcome.status {
            self.total_out = saved_total_out;
            return Err(err);
        }

        if outcome.produced < rem + size {
            self.total_out = saved_total_out;
            return Err(AecError::DataError);
        }

        output.copy_from_slice(&out_tmp[rem..rem + size]);
        self.total_out = saved_total_out + size;
        Ok(size)
    }

    fn reset_state_for_range(&mut self) {
        if self.pp {
            self.ref_present = true;
            self.encoded_block_size = self.params.block_size - 1;
        } else {
            self.ref_present = false;
            self.encoded_block_size = self.params.block_size;
        }
        self.rsip = 0;
        self.flush_start = 0;
        self.acc = 0;
        self.bitp = 0;
        self.fs = 0;
        self.mode = DecodeMode::Id;
    }

    fn step(
        &mut self,
        input: &[u8],
        in_pos: &mut usize,
        output: &mut [u8],
        out_pos: &mut usize,
        avail_out: &mut usize,
    ) -> Step {
        match self.mode {
            DecodeMode::Id => self.m_id(input, in_pos),
            DecodeMode::NextCds => self.m_next_cds(input, in_pos, output, out_pos),
            DecodeMode::LowEntropy => self.m_low_entropy(input, in_pos),
            DecodeMode::LowEntropyRef => self.m_low_entropy_ref(input, in_pos, avail_out),
            DecodeMode::ZeroBlock => self.m_zero_block(input, in_pos, avail_out),
            DecodeMode::ZeroOutput => self.m_zero_output(avail_out),
            DecodeMode::Se => self.m_se(input, in_pos, avail_out),
            DecodeMode::SeDecode => self.m_se_decode(input, in_pos, avail_out),
            DecodeMode::Split => self.m_split(input, in_pos, avail_out),
            DecodeMode::SplitFs => self.m_split_fs(input, in_pos),
            DecodeMode::SplitOutput => self.m_split_output(input, in_pos, avail_out),
            DecodeMode::Uncomp => self.m_uncomp(input, in_pos, avail_out),
            DecodeMode::UncompCopy => self.m_uncomp_copy(input, in_pos, avail_out),
            DecodeMode::Error => Step::Error,
        }
    }

    fn has_bufferspace(&self, input: &[u8], in_pos: usize, avail_out: usize) -> bool {
        input.len() - in_pos >= self.in_blklen && avail_out >= self.out_blklen
    }

    fn put_sample(&mut self, sample: u32, avail_out: &mut usize) {
        self.rsi_buffer[self.rsip] = sample;
        self.rsip += 1;
        *avail_out -= self.params.bytes_per_sample;
    }

    fn direct_get(&mut self, input: &[u8], in_pos: &mut usize, n: u32) -> u32 {
        let n_usize = n as usize;
        if self.bitp < n_usize {
            let max_bytes = (63 - self.bitp) >> 3;
            let b = max_bytes.min(input.len() - *in_pos);
            for &byte in &input[*in_pos..*in_pos + b] {
                self.acc = (self.acc << 8) | u64::from(byte);
            }
            *in_pos += b;
            self.bitp += b << 3;
        }

        self.bitp = self.bitp.saturating_sub(n_usize);
        let mask = u64::MAX >> (64 - n_usize);
        ((self.acc >> self.bitp) & mask) as u32
    }

    fn direct_get_fs(&mut self, input: &[u8], in_pos: &mut usize) -> u32 {
        let mut fs = 0u32;
        if self.bitp > 0 {
            self.acc &= u64::MAX >> (64 - self.bitp);
        } else {
            self.acc = 0;
        }

        while self.acc == 0 {
            if input.len() - *in_pos < 7 {
                return 0;
            }
            let s = &input[*in_pos..*in_pos + 7];
            self.acc = (u64::from(s[0]) << 48)
                | (u64::from(s[1]) << 40)
                | (u64::from(s[2]) << 32)
                | (u64::from(s[3]) << 24)
                | (u64::from(s[4]) << 16)
                | (u64::from(s[5]) << 8)
                | u64::from(s[6]);
            *in_pos += 7;
            fs = fs.saturating_add(self.bitp as u32);
            self.bitp = 56;
        }

        let i = 63 - self.acc.leading_zeros() as usize;
        fs = fs.saturating_add((self.bitp - i - 1) as u32);
        self.bitp = i;
        fs
    }

    fn bits_ask(&mut self, input: &[u8], in_pos: &mut usize, n: u32) -> bool {
        let n_usize = n as usize;
        while self.bitp < n_usize {
            if *in_pos >= input.len() {
                return false;
            }
            self.acc = (self.acc << 8) | u64::from(input[*in_pos]);
            *in_pos += 1;
            self.bitp += 8;
        }
        true
    }

    fn bits_get(&self, n: u32) -> u32 {
        let n_usize = n as usize;
        let mask = u64::MAX >> (64 - n_usize);
        ((self.acc >> (self.bitp - n_usize)) & mask) as u32
    }

    fn bits_drop(&mut self, n: u32) {
        self.bitp -= n as usize;
    }

    fn fs_ask(&mut self, input: &[u8], in_pos: &mut usize) -> bool {
        if self.bitp > 0 {
            let mask = u64::MAX >> (64 - self.bitp);
            let rem = self.acc & mask;
            if rem != 0 {
                let highest = 63 - rem.leading_zeros() as usize;
                self.fs = self.fs.saturating_add((self.bitp - 1 - highest) as u32);
                self.bitp = highest + 1;
                return true;
            }
            self.fs = self.fs.saturating_add(self.bitp as u32);
            self.bitp = 0;
            self.acc = 0;
        }

        let rest = &input[*in_pos..];
        let mut zero_bytes = 0usize;
        for chunk in rest.chunks_exact(8) {
            if chunk != [0u8; 8] {
                break;
            }
            zero_bytes += 8;
        }
        for &b in &rest[zero_bytes..] {
            if b != 0 {
                break;
            }
            zero_bytes += 1;
        }
        if zero_bytes > 0 {
            let zero_bits = u32::try_from(zero_bytes)
                .unwrap_or(u32::MAX)
                .saturating_mul(8);
            self.fs = self.fs.saturating_add(zero_bits);
            *in_pos += zero_bytes;
        }

        if *in_pos >= input.len() {
            return false;
        }

        let b = input[*in_pos];
        *in_pos += 1;
        self.acc = u64::from(b);
        let highest = 7 - b.leading_zeros() as usize;
        self.fs = self.fs.saturating_add((7 - highest) as u32);
        self.bitp = highest + 1;
        true
    }

    fn fs_drop(&mut self) {
        self.fs = 0;
        self.bitp -= 1;
    }

    fn copysample(&mut self, input: &[u8], in_pos: &mut usize, avail_out: &mut usize) -> bool {
        if !self.bits_ask(input, in_pos, self.params.bits_per_sample)
            || *avail_out < self.params.bytes_per_sample
        {
            return false;
        }
        let sample = self.bits_get(self.params.bits_per_sample);
        self.put_sample(sample, avail_out);
        self.bits_drop(self.params.bits_per_sample);
        true
    }

    fn m_id(&mut self, input: &[u8], in_pos: &mut usize) -> Step {
        let id_len = self.params.id_len;
        if input.len() - *in_pos >= self.in_blklen {
            self.id = self.direct_get(input, in_pos, id_len) as usize;
        } else {
            if !self.bits_ask(input, in_pos, id_len) {
                self.mode = DecodeMode::Id;
                return Step::Exit;
            }
            self.id = self.bits_get(id_len) as usize;
            self.bits_drop(id_len);
        }

        let modi = 1usize << id_len;
        self.mode = if self.id == 0 {
            DecodeMode::LowEntropy
        } else if self.id == modi - 1 {
            DecodeMode::Uncomp
        } else {
            DecodeMode::Split
        };
        Step::Continue
    }

    fn m_next_cds(
        &mut self,
        input: &[u8],
        in_pos: &mut usize,
        output: &mut [u8],
        out_pos: &mut usize,
    ) -> Step {
        if self.rsip == self.rsi_size {
            if let Some(offsets) = self.offsets.as_mut() {
                let bit_offset = ((self.total_in + *in_pos) * 8).saturating_sub(self.bitp);
                offsets.push(bit_offset);
            }
            self.flush_output(output, out_pos);
            self.flush_start = 0;
            self.rsip = 0;
            if self.pp {
                self.ref_present = true;
                self.encoded_block_size = self.params.block_size - 1;
            }
            if (self.params.flags & AEC_PAD_RSI) != 0 {
                self.bitp -= self.bitp % 8;
            }
        } else {
            self.ref_present = false;
            self.encoded_block_size = self.params.block_size;
        }
        self.m_id(input, in_pos)
    }

    fn m_low_entropy(&mut self, input: &[u8], in_pos: &mut usize) -> Step {
        if !self.bits_ask(input, in_pos, 1) {
            return Step::Exit;
        }
        self.id = self.bits_get(1) as usize;
        self.bits_drop(1);
        self.mode = DecodeMode::LowEntropyRef;
        Step::Continue
    }

    fn m_low_entropy_ref(
        &mut self,
        input: &[u8],
        in_pos: &mut usize,
        avail_out: &mut usize,
    ) -> Step {
        if self.ref_present && !self.copysample(input, in_pos, avail_out) {
            return Step::Exit;
        }
        self.mode = if self.id == 1 {
            DecodeMode::Se
        } else {
            DecodeMode::ZeroBlock
        };
        Step::Continue
    }

    fn m_zero_block(&mut self, input: &[u8], in_pos: &mut usize, avail_out: &mut usize) -> Step {
        if !self.fs_ask(input, in_pos) {
            return Step::Exit;
        }
        let mut zero_blocks = self.fs.saturating_add(1);
        self.fs_drop();

        if zero_blocks == ROS {
            let b = self.rsip / self.params.block_size;
            zero_blocks = (self.params.rsi - b).min(64 - (b % 64)) as u32;
        } else if zero_blocks > ROS {
            zero_blocks -= 1;
        }

        if (zero_blocks as usize) > (u32::MAX as usize) / self.params.block_size {
            return Step::Error;
        }
        let zero_samples =
            zero_blocks as usize * self.params.block_size - usize::from(self.ref_present);
        if self.rsi_size - self.rsip < zero_samples {
            return Step::Error;
        }

        let zero_bytes = zero_samples * self.params.bytes_per_sample;
        if *avail_out >= zero_bytes {
            self.rsi_buffer[self.rsip..self.rsip + zero_samples].fill(0);
            self.rsip += zero_samples;
            *avail_out -= zero_bytes;
            self.mode = DecodeMode::NextCds;
        } else {
            self.sample_counter = zero_samples;
            self.mode = DecodeMode::ZeroOutput;
        }
        Step::Continue
    }

    fn m_zero_output(&mut self, avail_out: &mut usize) -> Step {
        while self.sample_counter > 0 {
            if *avail_out < self.params.bytes_per_sample {
                return Step::Exit;
            }
            self.put_sample(0, avail_out);
            self.sample_counter -= 1;
        }
        self.mode = DecodeMode::NextCds;
        Step::Continue
    }

    fn m_se(&mut self, input: &[u8], in_pos: &mut usize, avail_out: &mut usize) -> Step {
        if self.has_bufferspace(input, *in_pos, *avail_out) {
            let mut i = usize::from(self.ref_present);
            while i < self.params.block_size {
                let m = self.direct_get_fs(input, in_pos) as usize;
                if m > SE_TABLE_SIZE {
                    return Step::Error;
                }
                let (ti, tms) = SE_TABLE[m];
                let d1 = (m as i32 - tms) as u32;
                if (i & 1) == 0 {
                    self.put_sample(ti.wrapping_sub(d1 as i32) as u32, avail_out);
                    i += 1;
                }
                self.put_sample(d1, avail_out);
                i += 1;
            }
            self.mode = DecodeMode::NextCds;
        } else {
            self.sample_counter = usize::from(self.ref_present);
            self.mode = DecodeMode::SeDecode;
        }
        Step::Continue
    }

    fn m_se_decode(&mut self, input: &[u8], in_pos: &mut usize, avail_out: &mut usize) -> Step {
        while self.sample_counter < self.params.block_size {
            if !self.fs_ask(input, in_pos) {
                return Step::Exit;
            }
            let m = self.fs as usize;
            if m > SE_TABLE_SIZE {
                return Step::Error;
            }
            let (ti, tms) = SE_TABLE[m];
            let d1 = (m as i32 - tms) as u32;

            if (self.sample_counter & 1) == 0 {
                if *avail_out < self.params.bytes_per_sample {
                    return Step::Exit;
                }
                self.put_sample(ti.wrapping_sub(d1 as i32) as u32, avail_out);
                self.sample_counter += 1;
            }

            if *avail_out < self.params.bytes_per_sample {
                return Step::Exit;
            }
            self.put_sample(d1, avail_out);
            self.sample_counter += 1;
            self.fs_drop();
        }
        self.mode = DecodeMode::NextCds;
        Step::Continue
    }

    fn m_split(&mut self, input: &[u8], in_pos: &mut usize, avail_out: &mut usize) -> Step {
        if self.has_bufferspace(input, *in_pos, *avail_out) {
            let k = (self.id - 1) as u32;
            let binary_part = (k as usize * self.encoded_block_size) / 8 + 9;
            let base = if self.ref_present {
                let r = self.direct_get(input, in_pos, self.params.bits_per_sample);
                self.rsi_buffer[self.rsip] = r;
                self.rsip + 1
            } else {
                self.rsip
            };

            for i in 0..self.encoded_block_size {
                let fs = self.direct_get_fs(input, in_pos);
                self.rsi_buffer[base + i] = fs.wrapping_shl(k);
            }

            if k > 0 && input.len() - *in_pos < binary_part {
                return Step::Error;
            }

            if k > 0 {
                for i in 0..self.encoded_block_size {
                    let lsb = self.direct_get(input, in_pos, k);
                    self.rsi_buffer[base + i] = self.rsi_buffer[base + i].wrapping_add(lsb);
                }
            }

            self.rsip += self.params.block_size;
            *avail_out -= self.out_blklen;
            self.mode = DecodeMode::NextCds;
        } else {
            if self.ref_present && !self.copysample(input, in_pos, avail_out) {
                return Step::Exit;
            }
            self.sample_counter = 0;
            self.mode = DecodeMode::SplitFs;
        }
        Step::Continue
    }

    fn m_split_fs(&mut self, input: &[u8], in_pos: &mut usize) -> Step {
        let k = (self.id - 1) as u32;
        while self.sample_counter < self.encoded_block_size {
            if !self.fs_ask(input, in_pos) {
                return Step::Exit;
            }
            self.rsi_buffer[self.rsip + self.sample_counter] = self.fs.wrapping_shl(k);
            self.fs_drop();
            self.sample_counter += 1;
        }
        self.sample_counter = 0;
        self.mode = DecodeMode::SplitOutput;
        Step::Continue
    }

    fn m_split_output(&mut self, input: &[u8], in_pos: &mut usize, avail_out: &mut usize) -> Step {
        let k = (self.id - 1) as u32;
        while self.sample_counter < self.encoded_block_size {
            if !self.bits_ask(input, in_pos, k) || *avail_out < self.params.bytes_per_sample {
                return Step::Exit;
            }
            if k > 0 {
                let lsb = self.bits_get(k);
                self.rsi_buffer[self.rsip] = self.rsi_buffer[self.rsip].wrapping_add(lsb);
            }
            self.rsip += 1;
            *avail_out -= self.params.bytes_per_sample;
            self.bits_drop(k);
            self.sample_counter += 1;
        }
        self.mode = DecodeMode::NextCds;
        Step::Continue
    }

    fn m_uncomp(&mut self, input: &[u8], in_pos: &mut usize, avail_out: &mut usize) -> Step {
        if self.has_bufferspace(input, *in_pos, *avail_out) {
            let bps = self.params.bits_per_sample;
            for i in 0..self.params.block_size {
                self.rsi_buffer[self.rsip + i] = self.direct_get(input, in_pos, bps);
            }
            self.rsip += self.params.block_size;
            *avail_out -= self.out_blklen;
            self.mode = DecodeMode::NextCds;
        } else {
            self.sample_counter = self.params.block_size;
            self.mode = DecodeMode::UncompCopy;
        }
        Step::Continue
    }

    fn m_uncomp_copy(&mut self, input: &[u8], in_pos: &mut usize, avail_out: &mut usize) -> Step {
        while self.sample_counter > 0 {
            if !self.copysample(input, in_pos, avail_out) {
                return Step::Exit;
            }
            self.sample_counter -= 1;
        }
        self.mode = DecodeMode::NextCds;
        Step::Continue
    }

    fn flush_output(&mut self, output: &mut [u8], out_pos: &mut usize) {
        let fmt = self.params.sample_format;
        let flush_end = self.rsip;

        if self.pp {
            if self.flush_start == 0 && flush_end > 0 {
                let mut ref_val = self.rsi_buffer[0];
                if (self.params.flags & AEC_DATA_SIGNED) != 0 {
                    let m = 1u32 << (self.params.bits_per_sample - 1);
                    ref_val = (ref_val ^ m).wrapping_sub(m);
                }
                self.last_out = ref_val;
                write_sample(fmt, output, out_pos, ref_val);
                self.flush_start += 1;
            }

            let mut data = self.last_out;
            let xmax = self.params.xmax;

            if self.params.xmin == 0 {
                let med = xmax / 2 + 1;
                for &d in &self.rsi_buffer[self.flush_start..flush_end] {
                    let half_d = (d >> 1) + (d & 1);
                    let mask = if (data & med) != 0 { xmax } else { 0 };
                    if half_d <= (mask ^ data) {
                        data = data.wrapping_add((d >> 1) ^ (!((d & 1).wrapping_sub(1))));
                    } else {
                        data = mask ^ d;
                    }
                    write_sample(fmt, output, out_pos, data);
                }
            } else {
                for &d in &self.rsi_buffer[self.flush_start..flush_end] {
                    let half_d = (d >> 1) + (d & 1);
                    if (data as i32) < 0 {
                        if half_d <= xmax.wrapping_add(data).wrapping_add(1) {
                            data = data.wrapping_add((d >> 1) ^ (!((d & 1).wrapping_sub(1))));
                        } else {
                            data = d.wrapping_sub(xmax).wrapping_sub(1);
                        }
                    } else if half_d <= xmax.wrapping_sub(data) {
                        data = data.wrapping_add((d >> 1) ^ (!((d & 1).wrapping_sub(1))));
                    } else {
                        data = xmax.wrapping_sub(d);
                    }
                    write_sample(fmt, output, out_pos, data);
                }
            }
            self.last_out = data;
        } else {
            for &val in &self.rsi_buffer[self.flush_start..flush_end] {
                write_sample(fmt, output, out_pos, val);
            }
        }

        self.flush_start = flush_end;
    }
}

pub fn buffer_decode(params: Params, input: &[u8], output: &mut [u8]) -> Result<usize, AecError> {
    let mut dec = Decoder::new(params)?;
    let outcome = dec.decode(input, output, Flush::Flush);
    outcome.status.map(|()| outcome.produced)
}

fn write_sample(fmt: SampleFormat, output: &mut [u8], out_pos: &mut usize, data: u32) {
    match fmt {
        SampleFormat::U8 => {
            output[*out_pos] = data as u8;
            *out_pos += 1;
        }
        SampleFormat::Lsb16 => {
            output[*out_pos..*out_pos + 2].copy_from_slice(&(data as u16).to_le_bytes());
            *out_pos += 2;
        }
        SampleFormat::Msb16 => {
            output[*out_pos..*out_pos + 2].copy_from_slice(&(data as u16).to_be_bytes());
            *out_pos += 2;
        }
        SampleFormat::Lsb24 => {
            output[*out_pos] = data as u8;
            output[*out_pos + 1] = (data >> 8) as u8;
            output[*out_pos + 2] = (data >> 16) as u8;
            *out_pos += 3;
        }
        SampleFormat::Msb24 => {
            output[*out_pos] = (data >> 16) as u8;
            output[*out_pos + 1] = (data >> 8) as u8;
            output[*out_pos + 2] = data as u8;
            *out_pos += 3;
        }
        SampleFormat::Lsb32 => {
            output[*out_pos..*out_pos + 4].copy_from_slice(&data.to_le_bytes());
            *out_pos += 4;
        }
        SampleFormat::Msb32 => {
            output[*out_pos..*out_pos + 4].copy_from_slice(&data.to_be_bytes());
            *out_pos += 4;
        }
    }
}
