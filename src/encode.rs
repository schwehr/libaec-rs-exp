use crate::error::{AecError, Flush};
use crate::params::{Params, SampleFormat, ValidatedParams};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EncodeMode {
    GetBlock,
    GetRsiResumable,
    FinalBytePending,
    Done,
}

struct BitWriter {
    queue: Vec<u8>,
    queue_pos: usize,
    pending: u8,
    free_bits: u32,
    bytes_flushed_before_pending: usize,
}

impl BitWriter {
    fn new(capacity: usize) -> Self {
        Self {
            queue: Vec::with_capacity(capacity),
            queue_pos: 0,
            pending: 0,
            free_bits: 8,
            bytes_flushed_before_pending: 0,
        }
    }

    fn emit(&mut self, data: u32, mut bits: u32) {
        if bits == 0 {
            return;
        }
        let data = if bits < 32 {
            data & ((1u32 << bits) - 1)
        } else {
            data
        };
        if bits <= self.free_bits {
            self.free_bits -= bits;
            self.pending |= (data << self.free_bits) as u8;
        } else {
            bits -= self.free_bits;
            let first = self.pending | ((u64::from(data) >> bits) as u8);
            self.push_byte(first);

            while bits > 8 {
                bits -= 8;
                self.push_byte((data >> bits) as u8);
            }

            self.free_bits = 8 - bits;
            self.pending = (data << self.free_bits) as u8;
        }
    }

    fn emit_fs(&mut self, mut fs: u32) {
        if fs < self.free_bits {
            self.free_bits -= fs + 1;
            self.pending |= 1u8 << self.free_bits;
            return;
        }
        fs -= self.free_bits;
        self.push_byte(self.pending);
        self.pending = 0;
        self.free_bits = 8;

        let zero_bytes = fs / 8;
        for _ in 0..zero_bytes {
            self.push_byte(0);
        }
        let rem = fs % 8;
        self.free_bits = 7 - rem;
        self.pending = 1u8 << self.free_bits;
    }

    fn emit_block_fs(&mut self, block: &[u32], k: u32) {
        for &sample in block {
            self.emit_fs(sample >> k);
        }
    }

    fn emit_block_lsb(&mut self, block: &[u32], bits: u32) {
        let mask = if bits < 32 {
            (1u64 << bits) - 1
        } else {
            u64::MAX
        };
        let mut used = 8 - self.free_bits;
        let mut acc = u64::from(self.pending) << 56;

        for &sample in block {
            let val = u64::from(sample) & mask;
            if used + bits <= 64 {
                let shift = 64 - (used + bits);
                acc |= val << shift;
                used += bits;
            } else {
                while used >= 8 {
                    self.push_byte((acc >> 56) as u8);
                    acc <<= 8;
                    used -= 8;
                }
                let shift = 64 - (used + bits);
                acc |= val << shift;
                used += bits;
            }
        }

        while used > 8 {
            self.push_byte((acc >> 56) as u8);
            acc <<= 8;
            used -= 8;
        }

        if used == 8 {
            // Keep the full byte in `pending` with free_bits = 0, matching C `emitblock`.
            self.pending = (acc >> 56) as u8;
            self.free_bits = 0;
        } else {
            self.pending = (acc >> 56) as u8;
            self.free_bits = 8 - used;
        }
    }

    fn push_byte(&mut self, byte: u8) {
        self.queue.push(byte);
        self.bytes_flushed_before_pending += 1;
    }

    fn bit_position(&self) -> usize {
        self.bytes_flushed_before_pending * 8 + (8 - self.free_bits as usize)
    }

    fn has_pending_queue(&self) -> bool {
        self.queue_pos < self.queue.len()
    }

    fn drain_to(&mut self, output: &mut [u8], out_pos: &mut usize) -> bool {
        let avail_out = output.len() - *out_pos;
        let remaining = self.queue.len() - self.queue_pos;
        let n = avail_out.min(remaining);
        output[*out_pos..*out_pos + n]
            .copy_from_slice(&self.queue[self.queue_pos..self.queue_pos + n]);
        *out_pos += n;
        self.queue_pos += n;
        if self.queue_pos == self.queue.len() {
            self.queue.clear();
            self.queue_pos = 0;
            true
        } else {
            false
        }
    }
}

pub struct Encoder {
    params: ValidatedParams,
    rsi_samples: usize,
    rsi_byte_len: usize,
    data_raw: Vec<u32>,
    data_pp: Vec<u32>,
    sample_idx: usize,
    blocks_avail: usize,
    blocks_dispensed: usize,
    block_idx: usize,
    uncomp_len: usize,
    ref_present: bool,
    ref_sample: u32,
    zero_ref: bool,
    zero_ref_sample: u32,
    zero_blocks: usize,
    block_nonzero: bool,
    k: usize,
    mode: EncodeMode,
    flush_requested: bool,
    flushed: bool,
    ready_to_capture_rsi: bool,
    offsets: Option<Vec<usize>>,
    writer: BitWriter,
    total_in: usize,
    total_out: usize,
}

impl Encoder {
    pub fn new(params: Params) -> Result<Self, AecError> {
        let validated = ValidatedParams::validate(params, true)?;
        let rsi_samples = validated.rsi * validated.block_size;
        let rsi_byte_len = rsi_samples * validated.bytes_per_sample;
        let cds_cap = (validated.id_len as usize
            + validated.block_size * validated.bits_per_sample as usize)
            / 8
            + 16;

        let data_pp = vec![0u32; rsi_samples];
        let data_raw = if validated.preprocess() {
            vec![0u32; rsi_samples]
        } else {
            Vec::new()
        };

        let uncomp_len = validated.block_size * validated.bits_per_sample as usize;

        Ok(Self {
            params: validated,
            rsi_samples,
            rsi_byte_len,
            data_raw,
            data_pp,
            sample_idx: 0,
            blocks_avail: 0,
            blocks_dispensed: 0,
            block_idx: 0,
            uncomp_len,
            ref_present: false,
            ref_sample: 0,
            zero_ref: false,
            zero_ref_sample: 0,
            zero_blocks: 0,
            block_nonzero: false,
            k: 0,
            mode: EncodeMode::GetBlock,
            flush_requested: false,
            flushed: false,
            ready_to_capture_rsi: false,
            offsets: None,
            writer: BitWriter::new(cds_cap),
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

    pub fn encode(&mut self, input: &[u8], output: &mut [u8], flush: Flush) -> (usize, usize) {
        self.flush_requested = flush == Flush::Flush;
        let mut in_pos = 0usize;
        let mut out_pos = 0usize;

        loop {
            if self.writer.has_pending_queue() {
                let drained = self.writer.drain_to(output, &mut out_pos);
                if !drained || out_pos == output.len() {
                    break;
                }
            }

            match self.mode {
                EncodeMode::Done => break,
                EncodeMode::FinalBytePending => {
                    if out_pos < output.len() {
                        output[out_pos] = self.writer.pending;
                        out_pos += 1;
                        self.flushed = true;
                        self.mode = EncodeMode::Done;
                    }
                    break;
                }
                EncodeMode::GetBlock => {
                    if self.block_nonzero {
                        self.block_nonzero = false;
                        self.encode_selected_block();
                        self.after_block_emitted();
                        if self.writer.has_pending_queue()
                            && (!self.writer.drain_to(output, &mut out_pos)
                                || out_pos == output.len())
                        {
                            break;
                        }
                        continue;
                    }

                    if self.blocks_avail == 0 {
                        self.blocks_avail = self.params.rsi - 1;
                        self.block_idx = 0;
                        self.blocks_dispensed = 1;
                        if input.len() - in_pos >= self.rsi_byte_len {
                            self.ready_to_capture_rsi = true;
                            self.read_rsi(&input[in_pos..in_pos + self.rsi_byte_len]);
                            in_pos += self.rsi_byte_len;
                            if self.params.preprocess() {
                                self.preprocess();
                            }
                            self.process_current_block();
                        } else {
                            self.sample_idx = 0;
                            self.mode = EncodeMode::GetRsiResumable;
                        }
                    } else {
                        if self.ref_present {
                            self.ref_present = false;
                            self.uncomp_len =
                                self.params.block_size * self.params.bits_per_sample as usize;
                        }
                        self.block_idx += self.params.block_size;
                        self.blocks_dispensed += 1;
                        self.blocks_avail -= 1;
                        self.process_current_block();
                    }
                }
                EncodeMode::GetRsiResumable => {
                    let bps_bytes = self.params.bytes_per_sample;
                    let mut filled_rsi = false;
                    let mut finished_stream = false;

                    while self.sample_idx < self.rsi_samples {
                        if input.len() - in_pos >= bps_bytes {
                            let sample = read_sample(
                                self.params.sample_format,
                                &input[in_pos..in_pos + bps_bytes],
                            );
                            in_pos += bps_bytes;
                            if self.params.preprocess() {
                                self.data_raw[self.sample_idx] = sample;
                            } else {
                                self.data_pp[self.sample_idx] = sample;
                            }
                            self.sample_idx += 1;
                            if self.sample_idx == self.rsi_samples {
                                filled_rsi = true;
                                break;
                            }
                        } else if self.flush_requested {
                            if self.sample_idx > 0 {
                                self.blocks_avail = (self.sample_idx - 1) / self.params.block_size;
                                let last = if self.params.preprocess() {
                                    self.data_raw[self.sample_idx - 1]
                                } else {
                                    self.data_pp[self.sample_idx - 1]
                                };
                                let dst = if self.params.preprocess() {
                                    &mut self.data_raw[self.sample_idx..self.rsi_samples]
                                } else {
                                    &mut self.data_pp[self.sample_idx..self.rsi_samples]
                                };
                                dst.fill(last);
                                break;
                            } else {
                                self.writer.emit(0, self.writer.free_bits);
                                self.mode = EncodeMode::FinalBytePending;
                                finished_stream = true;
                                break;
                            }
                        } else {
                            self.total_in += in_pos;
                            self.total_out += out_pos;
                            return (in_pos, out_pos);
                        }
                    }

                    if finished_stream {
                        continue;
                    }

                    if filled_rsi {
                        self.ready_to_capture_rsi = true;
                    }
                    if self.params.preprocess() {
                        self.preprocess();
                    }
                    self.mode = EncodeMode::GetBlock;
                    self.process_current_block();
                }
            }

            if self.writer.has_pending_queue()
                && (!self.writer.drain_to(output, &mut out_pos) || out_pos == output.len())
            {
                break;
            }
        }

        self.total_in += in_pos;
        self.total_out += out_pos;
        (in_pos, out_pos)
    }

    pub fn finish(self) -> Result<(), AecError> {
        if self.flush_requested && !self.flushed {
            Err(AecError::StreamError)
        } else {
            Ok(())
        }
    }

    fn process_current_block(&mut self) {
        let bs = self.params.block_size;
        let is_zero = self.data_pp[self.block_idx..self.block_idx + bs]
            .iter()
            .all(|&v| v == 0);

        if !is_zero {
            if self.zero_blocks > 0 {
                self.block_nonzero = true;
                self.encode_zero_blocks(false);
                self.after_block_emitted();
            } else {
                self.encode_selected_block();
                self.after_block_emitted();
            }
        } else {
            self.zero_blocks += 1;
            if self.zero_blocks == 1 {
                self.zero_ref = self.ref_present;
                self.zero_ref_sample = self.ref_sample;
            }
            if self.blocks_avail == 0 || self.blocks_dispensed.is_multiple_of(64) {
                let ros = self.zero_blocks > 4;
                self.encode_zero_blocks(ros);
                self.after_block_emitted();
            }
        }
    }

    fn after_block_emitted(&mut self) {
        if self.ready_to_capture_rsi && self.blocks_avail == 0 && !self.block_nonzero {
            if let Some(offsets) = self.offsets.as_mut() {
                offsets.push(self.writer.bit_position());
            }
            self.ready_to_capture_rsi = false;
        }
    }

    fn read_rsi(&mut self, src: &[u8]) {
        let dst = if self.params.preprocess() {
            &mut self.data_raw[..self.rsi_samples]
        } else {
            &mut self.data_pp[..self.rsi_samples]
        };

        match self.params.sample_format {
            SampleFormat::U8 => {
                for (d, &b) in dst.iter_mut().zip(src.iter()) {
                    *d = u32::from(b);
                }
            }
            SampleFormat::Lsb16 => {
                for (d, chunk) in dst.iter_mut().zip(src.chunks_exact(2)) {
                    *d = u32::from(u16::from_le_bytes([chunk[0], chunk[1]]));
                }
            }
            SampleFormat::Msb16 => {
                for (d, chunk) in dst.iter_mut().zip(src.chunks_exact(2)) {
                    *d = u32::from(u16::from_be_bytes([chunk[0], chunk[1]]));
                }
            }
            SampleFormat::Lsb24 => {
                for (d, chunk) in dst.iter_mut().zip(src.chunks_exact(3)) {
                    *d = u32::from(chunk[0])
                        | (u32::from(chunk[1]) << 8)
                        | (u32::from(chunk[2]) << 16);
                }
            }
            SampleFormat::Msb24 => {
                for (d, chunk) in dst.iter_mut().zip(src.chunks_exact(3)) {
                    *d = (u32::from(chunk[0]) << 16)
                        | (u32::from(chunk[1]) << 8)
                        | u32::from(chunk[2]);
                }
            }
            SampleFormat::Lsb32 => {
                for (d, chunk) in dst.iter_mut().zip(src.chunks_exact(4)) {
                    *d = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                }
            }
            SampleFormat::Msb32 => {
                for (d, chunk) in dst.iter_mut().zip(src.chunks_exact(4)) {
                    *d = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                }
            }
        }
    }

    fn preprocess(&mut self) {
        self.ref_present = true;
        self.ref_sample = self.data_raw[0];
        self.data_pp[0] = 0;

        if self.params.signed() {
            let xmax = self.params.xmax as i32;
            let xmin = self.params.xmin as i32;
            let m = 1u32 << (self.params.bits_per_sample - 1);
            let mut prev = (self.data_raw[0] ^ m).wrapping_sub(m) as i32;
            for i in 0..(self.rsi_samples - 1) {
                let curr = (self.data_raw[i + 1] ^ m).wrapping_sub(m) as i32;
                self.data_pp[i + 1] = if curr < prev {
                    let d = prev.wrapping_sub(curr) as u32;
                    let bound = xmax.wrapping_sub(prev) as u32;
                    if d <= bound {
                        2 * d - 1
                    } else {
                        xmax.wrapping_sub(curr) as u32
                    }
                } else {
                    let d = curr.wrapping_sub(prev) as u32;
                    let bound = prev.wrapping_sub(xmin) as u32;
                    if d <= bound {
                        2 * d
                    } else {
                        curr.wrapping_sub(xmin) as u32
                    }
                };
                prev = curr;
            }
        } else {
            let xmax = self.params.xmax;
            for i in 0..(self.rsi_samples - 1) {
                let prev = self.data_raw[i];
                let curr = self.data_raw[i + 1];
                self.data_pp[i + 1] = if curr >= prev {
                    let d = curr - prev;
                    if d <= prev {
                        2 * d
                    } else {
                        curr
                    }
                } else {
                    let d = prev - curr;
                    if d <= xmax - prev {
                        2 * d - 1
                    } else {
                        xmax - curr
                    }
                };
            }
        }

        self.uncomp_len = (self.params.block_size - 1) * self.params.bits_per_sample as usize;
    }

    fn block_fs(&self, k: usize) -> u64 {
        let bs = self.params.block_size;
        self.data_pp[self.block_idx..self.block_idx + bs]
            .iter()
            .map(|&v| u64::from(v >> k))
            .sum()
    }

    fn assess_splitting_option(&mut self) -> u64 {
        let ref_count = usize::from(self.ref_present);
        let this_bs = (self.params.block_size - ref_count) as u64;
        let mut len_min = u64::MAX;
        let mut k = self.k;
        let mut k_min = k;
        let mut no_turn = k == 0;
        let mut dir = true;

        loop {
            let fs_len = self.block_fs(k);
            let len = fs_len.saturating_add(this_bs * (k as u64 + 1));

            if len < len_min {
                if len_min < u64::MAX {
                    no_turn = true;
                }
                len_min = len;
                k_min = k;

                if dir {
                    if fs_len < this_bs || k >= self.params.kmax {
                        if no_turn {
                            break;
                        }
                        k = self.k - 1;
                        dir = false;
                        no_turn = true;
                    } else {
                        k += 1;
                    }
                } else {
                    if fs_len >= this_bs || k == 0 {
                        break;
                    }
                    k -= 1;
                }
            } else {
                if no_turn {
                    break;
                }
                k = self.k - 1;
                dir = false;
                no_turn = true;
            }
        }

        self.k = k_min;
        len_min
    }

    fn assess_se_option(&self) -> u64 {
        let bs = self.params.block_size;
        let block = &self.data_pp[self.block_idx..self.block_idx + bs];
        let limit = self.uncomp_len as u64;
        let mut len = 1u64;

        for pair in block.chunks_exact(2) {
            let d = u128::from(pair[0]) + u128::from(pair[1]);
            let pair_bits = d * (d + 1) / 2 + u128::from(pair[1]) + 1;
            len = len.saturating_add(u64::try_from(pair_bits).unwrap_or(u64::MAX));
            if len > limit {
                return u64::MAX;
            }
        }

        len
    }

    fn encode_selected_block(&mut self) {
        let split_len = if self.params.id_len > 1 {
            self.assess_splitting_option()
        } else {
            u64::MAX
        };
        let se_len = self.assess_se_option();
        let uncomp_len = self.uncomp_len as u64;

        if split_len < uncomp_len {
            if split_len < se_len {
                self.encode_splitting();
            } else {
                self.encode_se();
            }
        } else if uncomp_len <= se_len {
            self.encode_uncomp();
        } else {
            self.encode_se();
        }
    }

    fn encode_splitting(&mut self) {
        let k = self.k as u32;
        let id_len = self.params.id_len;
        let start = self.block_idx + usize::from(self.ref_present);
        let end = self.block_idx + self.params.block_size;

        self.writer.emit(k + 1, id_len);
        if self.ref_present {
            self.writer
                .emit(self.ref_sample, self.params.bits_per_sample);
        }
        self.writer.emit_block_fs(&self.data_pp[start..end], k);
        if k > 0 {
            self.writer.emit_block_lsb(&self.data_pp[start..end], k);
        }
    }

    fn encode_uncomp(&mut self) {
        let id_len = self.params.id_len;
        let bps = self.params.bits_per_sample;
        let end = self.block_idx + self.params.block_size;

        self.writer.emit((1u32 << id_len) - 1, id_len);
        if self.ref_present {
            self.writer.emit(self.ref_sample, bps);
            self.writer
                .emit_block_lsb(&self.data_pp[self.block_idx + 1..end], bps);
        } else {
            self.writer
                .emit_block_lsb(&self.data_pp[self.block_idx..end], bps);
        }
    }

    fn encode_se(&mut self) {
        let id_len = self.params.id_len;
        let end = self.block_idx + self.params.block_size;

        self.writer.emit(1, id_len + 1);
        if self.ref_present {
            self.writer
                .emit(self.ref_sample, self.params.bits_per_sample);
        }
        for pair in self.data_pp[self.block_idx..end].chunks_exact(2) {
            let d = pair[0] + pair[1];
            self.writer.emit_fs(d * (d + 1) / 2 + pair[1]);
        }
    }

    fn encode_zero_blocks(&mut self, ros: bool) {
        let id_len = self.params.id_len;
        self.writer.emit(0, id_len + 1);
        if self.zero_ref {
            self.writer
                .emit(self.zero_ref_sample, self.params.bits_per_sample);
        }
        let fs = if ros {
            4
        } else if self.zero_blocks >= 5 {
            self.zero_blocks as u32
        } else {
            (self.zero_blocks - 1) as u32
        };
        self.writer.emit_fs(fs);
        self.zero_blocks = 0;
    }
}

pub fn buffer_encode(params: Params, input: &[u8], output: &mut [u8]) -> Result<usize, AecError> {
    let mut enc = Encoder::new(params)?;
    let (_, out_len) = enc.encode(input, output, Flush::Flush);
    enc.finish()?;
    Ok(out_len)
}

fn read_sample(fmt: SampleFormat, src: &[u8]) -> u32 {
    match fmt {
        SampleFormat::U8 => u32::from(src[0]),
        SampleFormat::Lsb16 => u32::from(u16::from_le_bytes([src[0], src[1]])),
        SampleFormat::Msb16 => u32::from(u16::from_be_bytes([src[0], src[1]])),
        SampleFormat::Lsb24 => {
            u32::from(src[0]) | (u32::from(src[1]) << 8) | (u32::from(src[2]) << 16)
        }
        SampleFormat::Msb24 => {
            (u32::from(src[0]) << 16) | (u32::from(src[1]) << 8) | u32::from(src[2])
        }
        SampleFormat::Lsb32 => u32::from_le_bytes([src[0], src[1], src[2], src[3]]),
        SampleFormat::Msb32 => u32::from_be_bytes([src[0], src[1], src[2], src[3]]),
    }
}
