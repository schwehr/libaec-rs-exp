#include <cstdio>
#include <cstring>
#include <vector>

#ifdef TEST_AEC
#include <libaec.h>
#endif

#ifdef TEST_SZ
#include <szlib.h>
#endif

int main() {
    std::vector<unsigned char> src(128);
    for (size_t i = 0; i < src.size(); i++) {
        src[i] = static_cast<unsigned char>(i * 3);
    }

#ifdef TEST_AEC
    struct aec_stream strm {};
    strm.bits_per_sample = 8;
    strm.block_size = 16;
    strm.rsi = 4;
    strm.flags = AEC_DATA_PREPROCESS;

    std::vector<unsigned char> comp(256);
    strm.next_in = src.data();
    strm.avail_in = src.size();
    strm.next_out = comp.data();
    strm.avail_out = comp.size();
    if (aec_buffer_encode(&strm) != AEC_OK) {
        std::fprintf(stderr, "aec_buffer_encode failed\n");
        return 1;
    }

    std::vector<unsigned char> dec(src.size());
    struct aec_stream dstrm {};
    dstrm.bits_per_sample = 8;
    dstrm.block_size = 16;
    dstrm.rsi = 4;
    dstrm.flags = AEC_DATA_PREPROCESS;
    dstrm.next_in = comp.data();
    dstrm.avail_in = strm.total_out;
    dstrm.next_out = dec.data();
    dstrm.avail_out = dec.size();
    if (aec_buffer_decode(&dstrm) != AEC_OK || dec != src) {
        std::fprintf(stderr, "aec_buffer_decode failed\n");
        return 1;
    }
    std::printf("CMake libaec::aec consumer PASSED\n");
#endif

#ifdef TEST_SZ
    if (SZ_encoder_enabled() != 1) {
        return 1;
    }
    SZ_com_t param {SZ_NN_OPTION_MASK | SZ_MSB_OPTION_MASK, 8, 8, 16};
    std::vector<unsigned char> scomp(256);
    size_t scomp_len = scomp.size();
    if (SZ_BufftoBuffCompress(scomp.data(), &scomp_len, src.data(), src.size(), &param) != SZ_OK) {
        std::fprintf(stderr, "SZ_BufftoBuffCompress failed\n");
        return 1;
    }
    std::vector<unsigned char> sdec(src.size());
    size_t sdec_len = sdec.size();
    if (SZ_BufftoBuffDecompress(sdec.data(), &sdec_len, scomp.data(), scomp_len, &param) != SZ_OK
        || sdec_len != src.size() || sdec != src) {
        std::fprintf(stderr, "SZ_BufftoBuffDecompress failed\n");
        return 1;
    }
    std::printf("CMake libaec::sz consumer PASSED\n");
#endif

    return 0;
}
