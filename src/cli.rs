use std::fs::File;
use std::io::{self, Read, Write};

use crate::decode::Decoder;
use crate::encode::Encoder;
use crate::error::{AecError, Flush};
use crate::params::{
    Params, AEC_DATA_3BYTE, AEC_DATA_MSB, AEC_DATA_PREPROCESS, AEC_DATA_SIGNED, AEC_PAD_RSI,
    AEC_RESTRICTED,
};

const DEFAULT_CHUNK: usize = 10_485_760;

pub fn usage_text() -> &'static str {
    "NAME\n\taec - encode or decode files with Adaptive Entropy Coding\n\n\
     SYNOPSIS\n\taec [OPTION]... SOURCE DEST\n\n\
     OPTIONS\n\
     \t-3\n\t\t24 bit samples are stored in 3 bytes\n\
     \t-N\n\t\tdisable pre/post processing\n\
     \t-b size\n\t\tinternal buffer size in bytes\n\
     \t-d\n\t\tdecode SOURCE. If -d is not used: encode.\n\
     \t-j samples\n\t\tblock size in samples\n\
     \t-m\n\t\tsamples are MSB first. Default is LSB\n\
     \t-n bits\n\t\tbits per sample\n\
     \t-p\n\t\tpad RSI to byte boundary\n\
     \t-r blocks\n\t\treference sample interval in blocks\n\
     \t-s\n\t\tsamples are signed. Default is unsigned\n\
     \t-t\n\t\tuse restricted set of code options\n"
}

fn io_err(err: io::Error) -> String {
    format!("ERROR: I/O failure: {err}")
}

fn init_err(err: AecError) -> String {
    format!("ERROR: initialization failed ({})", err.to_code())
}

fn parse_param(args: &[&str], iarg: &mut usize) -> Result<usize, String> {
    let cur = args[*iarg];
    let val_str = if cur.len() == 2 {
        *iarg += 1;
        if *iarg >= args.len() || args[*iarg].starts_with('-') {
            return Err(usage_text().to_string());
        }
        args[*iarg]
    } else {
        &cur[2..]
    };
    val_str
        .parse::<usize>()
        .map_err(|_| usage_text().to_string())
}

pub fn run_cli(args: &[&str]) -> Result<(), String> {
    let mut chunk = DEFAULT_CHUNK;
    let mut bits_per_sample: u32 = 8;
    let mut block_size: u32 = 8;
    let mut rsi: u32 = 2;
    let mut flags: u32 = AEC_DATA_PREPROCESS;
    let mut decode_mode = false;
    let mut iarg = 0usize;

    while iarg + 2 < args.len() {
        let opt = args[iarg];
        if !opt.starts_with('-') || opt.len() < 2 {
            return Err(usage_text().to_string());
        }
        let flag = opt.as_bytes()[1] as char;
        match flag {
            '3' => flags |= AEC_DATA_3BYTE,
            'N' => flags &= !AEC_DATA_PREPROCESS,
            'b' => {
                chunk = parse_param(args, &mut iarg)?;
                if chunk == 0 {
                    return Err(usage_text().to_string());
                }
            }
            'd' => decode_mode = true,
            'j' => block_size = parse_param(args, &mut iarg)? as u32,
            'm' => flags |= AEC_DATA_MSB,
            'n' => bits_per_sample = parse_param(args, &mut iarg)? as u32,
            'p' => flags |= AEC_PAD_RSI,
            'r' => rsi = parse_param(args, &mut iarg)? as u32,
            's' => flags |= AEC_DATA_SIGNED,
            't' => flags |= AEC_RESTRICTED,
            _ => return Err(usage_text().to_string()),
        }
        iarg += 1;
    }

    if args.len().saturating_sub(iarg) != 2 {
        return Err(usage_text().to_string());
    }

    let infn = args[iarg];
    let outfn = args[iarg + 1];

    let bytes_per_sample = if bits_per_sample > 16 {
        if bits_per_sample <= 24 && (flags & AEC_DATA_3BYTE) != 0 {
            3
        } else {
            4
        }
    } else if bits_per_sample > 8 {
        2
    } else {
        1
    };
    let chunk_bytes = chunk
        .checked_mul(bytes_per_sample)
        .ok_or_else(|| "ERROR: buffer size overflow".to_string())?;

    let params = Params::new(bits_per_sample, block_size, rsi, flags);

    let mut infp = File::open(infn).map_err(|_| format!("ERROR: cannot open input file {infn}"))?;
    let mut outfp =
        File::create(outfn).map_err(|_| format!("ERROR: cannot open output file {outfn}"))?;

    let mut in_buf = vec![0u8; chunk_bytes];
    let mut out_buf = vec![0u8; chunk_bytes];

    if decode_mode {
        let mut dec = Decoder::new(params).map_err(init_err)?;
        run_decode_loop(&mut dec, &mut infp, &mut outfp, &mut in_buf, &mut out_buf)?;
    } else {
        let mut enc = Encoder::new(params).map_err(init_err)?;
        run_encode_loop(&mut enc, &mut infp, &mut outfp, &mut in_buf, &mut out_buf)?;
        let _ = enc.finish();
    }

    outfp.flush().map_err(io_err)?;
    Ok(())
}

fn fill_input(
    infp: &mut File,
    in_buf: &mut [u8],
    in_pos: &mut usize,
    in_len: &mut usize,
    input_avail: &mut bool,
) -> Result<(), String> {
    if *in_pos == *in_len && *input_avail {
        *in_len = infp.read(in_buf).map_err(io_err)?;
        *in_pos = 0;
        if *in_len < in_buf.len() {
            *input_avail = false;
        }
    }
    Ok(())
}

fn write_out(outfp: &mut File, data: &[u8]) -> Result<(), String> {
    if !data.is_empty() {
        outfp.write_all(data).map_err(io_err)?;
    }
    Ok(())
}

fn run_decode_loop(
    dec: &mut Decoder,
    infp: &mut File,
    outfp: &mut File,
    in_buf: &mut [u8],
    out_buf: &mut [u8],
) -> Result<(), String> {
    let mut input_avail = true;
    let mut in_len = 0usize;
    let mut in_pos = 0usize;

    loop {
        fill_input(infp, in_buf, &mut in_pos, &mut in_len, &mut input_avail)?;

        let outcome = dec.decode(&in_buf[in_pos..in_len], out_buf, Flush::NoFlush);
        in_pos += outcome.consumed;
        write_out(outfp, &out_buf[..outcome.produced])?;
        outcome
            .status
            .map_err(|e| format!("ERROR: {}", e.to_code()))?;

        if !input_avail && outcome.produced == 0 {
            break;
        }
    }
    Ok(())
}

fn run_encode_loop(
    enc: &mut Encoder,
    infp: &mut File,
    outfp: &mut File,
    in_buf: &mut [u8],
    out_buf: &mut [u8],
) -> Result<(), String> {
    let mut input_avail = true;
    let mut in_len = 0usize;
    let mut in_pos = 0usize;

    loop {
        fill_input(infp, in_buf, &mut in_pos, &mut in_len, &mut input_avail)?;

        let (consumed, produced) = enc.encode(&in_buf[in_pos..in_len], out_buf, Flush::NoFlush);
        in_pos += consumed;
        write_out(outfp, &out_buf[..produced])?;

        if !input_avail && in_pos == in_len && produced == 0 {
            break;
        }
    }

    loop {
        let (_, produced) = enc.encode(&[], out_buf, Flush::Flush);
        write_out(outfp, &out_buf[..produced])?;
        if produced < out_buf.len() {
            break;
        }
    }
    Ok(())
}
