#include <libaec.h>
#ifndef LIBAEC_DLL_EXPORTED
#error Version of libaec appears to be too old. Please upgrade.
#endif

#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

static_assert(AEC_VERSION_MAJOR == 1, "major version mismatch");
static_assert(AEC_VERSION_MINOR == 1, "minor version mismatch");
static_assert(AEC_VERSION_PATCH == 8, "patch version mismatch");

static void modify_aec_flags(unsigned int &flags, bool force_msb) {
    flags &= ~static_cast<unsigned int>(AEC_DATA_3BYTE);
    if (force_msb) {
        flags |= AEC_DATA_MSB;
    } else {
        flags &= ~static_cast<unsigned int>(AEC_DATA_MSB);
    }
}

static int run_eccodes_case(unsigned int bps, unsigned int bs, unsigned int rsi,
                            bool msb, const std::string *dump_path,
                            const std::string *read_path) {
    size_t n_vals = static_cast<size_t>(bs) * 12;
    size_t nbytes = (bps + 7) / 8;
    if (nbytes == 3) {
        nbytes = 4;
    }

    std::vector<uint8_t> encoded(nbytes * n_vals, 0);
    uint64_t mask = (1ULL << bps) - 1;
    for (size_t i = 0; i < n_vals; i++) {
        uint32_t v = static_cast<uint32_t>(((i * 37) + (i / 5) * 13) & mask);
        if (nbytes == 1) {
            encoded[i] = static_cast<uint8_t>(v);
        } else if (nbytes == 2) {
            uint16_t u16 = static_cast<uint16_t>(v);
            if (msb) {
                encoded[2 * i] = static_cast<uint8_t>(u16 >> 8);
                encoded[2 * i + 1] = static_cast<uint8_t>(u16);
            } else {
                std::memcpy(&encoded[2 * i], &u16, 2);
            }
        } else {
            if (msb) {
                encoded[4 * i] = static_cast<uint8_t>(v >> 24);
                encoded[4 * i + 1] = static_cast<uint8_t>(v >> 16);
                encoded[4 * i + 2] = static_cast<uint8_t>(v >> 8);
                encoded[4 * i + 3] = static_cast<uint8_t>(v);
            } else {
                std::memcpy(&encoded[4 * i], &v, 4);
            }
        }
    }

    unsigned int flags = AEC_DATA_PREPROCESS;
    modify_aec_flags(flags, msb);

    size_t buflen = (nbytes * n_vals) * 67 / 64 + 256;
    std::vector<uint8_t> buf(buflen, 0);

    // Intentionally leave strm uninitialized on stack (like ecCodes DataCcsdsPacking.cc)
    struct aec_stream strm;
    strm.flags = flags;
    strm.bits_per_sample = bps;
    strm.block_size = bs;
    strm.rsi = rsi;
    strm.next_out = buf.data();
    strm.avail_out = buflen;
    strm.next_in = encoded.data();
    strm.avail_in = encoded.size();

    if (aec_buffer_encode(&strm) != AEC_OK) {
        std::fprintf(stderr, "aec_buffer_encode failed (bps=%u bs=%u rsi=%u)\n", bps, bs, rsi);
        return 1;
    }
    size_t comp_len = strm.total_out;

    if (dump_path) {
        FILE *fp = std::fopen(dump_path->c_str(), "wb");
        if (!fp) return 1;
        std::fwrite(buf.data(), 1, comp_len, fp);
        std::fclose(fp);
    }

    std::vector<uint8_t> comp_in;
    if (read_path) {
        FILE *fp = std::fopen(read_path->c_str(), "rb");
        if (!fp) return 1;
        std::fseek(fp, 0, SEEK_END);
        long sz = std::ftell(fp);
        std::fseek(fp, 0, SEEK_SET);
        comp_in.resize(static_cast<size_t>(sz));
        if (sz > 0 && std::fread(comp_in.data(), 1, static_cast<size_t>(sz), fp) != static_cast<size_t>(sz)) {
            std::fclose(fp);
            return 1;
        }
        std::fclose(fp);
        if (comp_in.size() != comp_len || std::memcmp(comp_in.data(), buf.data(), comp_len) != 0) {
            std::fprintf(stderr, "Cross-library compressed byte mismatch for %s\n", read_path->c_str());
            return 1;
        }
    } else {
        comp_in.assign(buf.begin(), buf.begin() + comp_len);
    }

    std::vector<uint8_t> decoded(encoded.size(), 0);
    struct aec_stream dstrm;
    dstrm.flags = flags;
    dstrm.bits_per_sample = bps;
    dstrm.block_size = bs;
    dstrm.rsi = rsi;
    dstrm.next_in = comp_in.data();
    dstrm.avail_in = comp_in.size();
    dstrm.next_out = decoded.data();
    dstrm.avail_out = decoded.size();

    if (aec_buffer_decode(&dstrm) != AEC_OK) {
        std::fprintf(stderr, "aec_buffer_decode failed (bps=%u bs=%u rsi=%u)\n", bps, bs, rsi);
        return 1;
    }

    if (decoded != encoded) {
        std::fprintf(stderr, "Round-trip mismatch (bps=%u bs=%u rsi=%u msb=%d)\n",
                     bps, bs, rsi, msb ? 1 : 0);
        return 1;
    }
    return 0;
}

int main(int argc, char **argv) {
    if (std::strcmp(AEC_VERSION_STR, "1.1.8") != 0) {
        std::fprintf(stderr, "Unexpected AEC_VERSION_STR: %s\n", AEC_VERSION_STR);
        return 1;
    }

    std::string mode;
    std::string dir;
    if (argc == 3) {
        mode = argv[1];
        dir = argv[2];
    }

    if (mode == "--write" || mode == "--read") {
        struct InteropCase {
            unsigned int bps;
            unsigned int bs;
            unsigned int rsi;
            bool msb;
            const char *name;
        } cases[] = {
            {8, 16, 4, false, "bps8_lsb.rz"},
            {16, 16, 4, false, "bps16_lsb.rz"},
            {16, 16, 4, true, "bps16_msb.rz"},
            {24, 32, 8, false, "bps24_lsb.rz"},
            {32, 64, 16, true, "bps32_msb.rz"},
        };
        for (const auto &c : cases) {
            std::string path = dir + "/" + c.name;
            int rc = run_eccodes_case(
                c.bps, c.bs, c.rsi, c.msb,
                mode == "--write" ? &path : nullptr,
                mode == "--read" ? &path : nullptr);
            if (rc != 0) return rc;
        }
        std::printf("ecCodes interop (%s) PASSED\n", mode.c_str());
        return 0;
    }

    const unsigned int block_sizes[] = {8, 16, 32, 64};
    const unsigned int rsis[] = {1, 16, 128, 4096};

    for (unsigned int bps = 1; bps <= 32; bps++) {
        for (unsigned int bs : block_sizes) {
            for (unsigned int rsi : rsis) {
                if (run_eccodes_case(bps, bs, rsi, false, nullptr, nullptr) != 0)
                    return 1;
                if (run_eccodes_case(bps, bs, rsi, true, nullptr, nullptr) != 0)
                    return 1;
            }
        }
    }

    std::printf("ecCodes DataCcsdsPacking compatibility check PASSED\n");
    return 0;
}
