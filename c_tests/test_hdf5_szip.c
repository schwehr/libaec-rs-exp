#include <hdf5.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(cond, msg)                                                       \
    do {                                                                       \
        if (!(cond)) {                                                         \
            fprintf(stderr, "FAIL: %s (line %d)\n", (msg), __LINE__);          \
            return 1;                                                          \
        }                                                                      \
    } while (0)

static void fill_u8(uint8_t *buf, size_t n) {
    for (size_t i = 0; i < n; i++) {
        buf[i] = (uint8_t)((i * 7 + (i / 13) * 3) & 0xff);
    }
}

static void fill_u16(uint16_t *buf, size_t n) {
    for (size_t i = 0; i < n; i++) {
        buf[i] = (uint16_t)((i * 19 + (i % 17) * 5) & 0xffff);
    }
}

static void fill_i32(int32_t *buf, size_t n) {
    for (size_t i = 0; i < n; i++) {
        buf[i] = (int32_t)((int64_t)(i % 100) * 1000 - 50000);
    }
}

static void fill_f32(float *buf, size_t n) {
    for (size_t i = 0; i < n; i++) {
        buf[i] = (float)(sin((double)i * 0.1) * 100.0);
    }
}

static void fill_f64(double *buf, size_t n) {
    for (size_t i = 0; i < n; i++) {
        buf[i] = cos((double)i * 0.05) * 1000.0;
    }
}

static int write_dataset(hid_t file, const char *name, hid_t dtype,
                         hsize_t rows, hsize_t cols, hsize_t ch_rows,
                         hsize_t ch_cols, unsigned mask, unsigned ppb,
                         const void *data) {
    hsize_t dims[2] = {rows, cols};
    hsize_t cdims[2] = {ch_rows, ch_cols};
    hid_t space = H5Screate_simple(2, dims, NULL);
    CHECK(space >= 0, "H5Screate_simple");

    hid_t dcpl = H5Pcreate(H5P_DATASET_CREATE);
    CHECK(dcpl >= 0, "H5Pcreate");
    CHECK(H5Pset_chunk(dcpl, 2, cdims) >= 0, "H5Pset_chunk");
    CHECK(H5Pset_szip(dcpl, mask, ppb) >= 0, "H5Pset_szip");

    hid_t dset = H5Dcreate2(file, name, dtype, space, H5P_DEFAULT, dcpl, H5P_DEFAULT);
    CHECK(dset >= 0, "H5Dcreate2");
    CHECK(H5Dwrite(dset, dtype, H5S_ALL, H5S_ALL, H5P_DEFAULT, data) >= 0, "H5Dwrite");

    H5Dclose(dset);
    H5Pclose(dcpl);
    H5Sclose(space);
    return 0;
}

static int read_and_verify(hid_t file, const char *name, hid_t dtype,
                           size_t nbytes, const void *expected) {
    void *actual = malloc(nbytes);
    CHECK(actual != NULL, "malloc");
    hid_t dset = H5Dopen2(file, name, H5P_DEFAULT);
    CHECK(dset >= 0, "H5Dopen2");
    CHECK(H5Dread(dset, dtype, H5S_ALL, H5S_ALL, H5P_DEFAULT, actual) >= 0, "H5Dread");
    CHECK(memcmp(actual, expected, nbytes) == 0, name);
    H5Dclose(dset);
    free(actual);
    return 0;
}

int main(int argc, char **argv) {
    htri_t avail = H5Zfilter_avail(H5Z_FILTER_SZIP);
    CHECK(avail > 0, "H5Zfilter_avail(H5Z_FILTER_SZIP)");
    unsigned int filter_info = 0;
    CHECK(H5Zget_filter_info(H5Z_FILTER_SZIP, &filter_info) >= 0, "H5Zget_filter_info");
    CHECK((filter_info & H5Z_FILTER_CONFIG_ENCODE_ENABLED) != 0, "szip encode enabled");
    CHECK((filter_info & H5Z_FILTER_CONFIG_DECODE_ENABLED) != 0, "szip decode enabled");

    enum { MODE_BOTH, MODE_WRITE, MODE_READ } mode = MODE_BOTH;
    const char *path = "/tmp/libaec_rs_hdf5_test.h5";
    if (argc == 3 && strcmp(argv[1], "--write") == 0) {
        mode = MODE_WRITE;
        path = argv[2];
    } else if (argc == 3 && strcmp(argv[1], "--read") == 0) {
        mode = MODE_READ;
        path = argv[2];
    }

    const hsize_t u8_r = 34, u8_c = 13;
    const hsize_t u16_r = 20, u16_c = 25;
    const hsize_t i32_r = 32, i32_c = 19;
    const hsize_t f32_r = 16, f32_c = 16;
    const hsize_t f64_r = 16, f64_c = 64;

    uint8_t u8_data[34 * 13];
    uint16_t u16_data[20 * 25];
    int32_t i32_data[32 * 19];
    float f32_data[16 * 16];
    double f64_data[16 * 64];

    fill_u8(u8_data, sizeof(u8_data) / sizeof(u8_data[0]));
    fill_u16(u16_data, sizeof(u16_data) / sizeof(u16_data[0]));
    fill_i32(i32_data, sizeof(i32_data) / sizeof(i32_data[0]));
    fill_f32(f32_data, sizeof(f32_data) / sizeof(f32_data[0]));
    fill_f64(f64_data, sizeof(f64_data) / sizeof(f64_data[0]));

    if (mode == MODE_BOTH || mode == MODE_WRITE) {
        hid_t f = H5Fcreate(path, H5F_ACC_TRUNC, H5P_DEFAULT, H5P_DEFAULT);
        CHECK(f >= 0, "H5Fcreate");
        if (write_dataset(f, "u8_nn", H5T_NATIVE_UINT8, u8_r, u8_c, 17, 13,
                          H5_SZIP_NN_OPTION_MASK, 8, u8_data))
            return 1;
        if (write_dataset(f, "u16_ec", H5T_NATIVE_UINT16, u16_r, u16_c, 20, 25,
                          H5_SZIP_EC_OPTION_MASK, 16, u16_data))
            return 1;
        if (write_dataset(f, "i32_nn", H5T_NATIVE_INT32, i32_r, i32_c, 32, 19,
                          H5_SZIP_NN_OPTION_MASK, 16, i32_data))
            return 1;
        if (write_dataset(f, "f32_nn", H5T_NATIVE_FLOAT, f32_r, f32_c, 16, 16,
                          H5_SZIP_NN_OPTION_MASK, 8, f32_data))
            return 1;
        if (write_dataset(f, "f64_nn", H5T_NATIVE_DOUBLE, f64_r, f64_c, 16, 64,
                          H5_SZIP_NN_OPTION_MASK, 32, f64_data))
            return 1;
        H5Fclose(f);
    }

    if (mode == MODE_BOTH || mode == MODE_READ) {
        hid_t f = H5Fopen(path, H5F_ACC_RDONLY, H5P_DEFAULT);
        CHECK(f >= 0, "H5Fopen");
        if (read_and_verify(f, "u8_nn", H5T_NATIVE_UINT8, sizeof(u8_data), u8_data))
            return 1;
        if (read_and_verify(f, "u16_ec", H5T_NATIVE_UINT16, sizeof(u16_data), u16_data))
            return 1;
        if (read_and_verify(f, "i32_nn", H5T_NATIVE_INT32, sizeof(i32_data), i32_data))
            return 1;
        if (read_and_verify(f, "f32_nn", H5T_NATIVE_FLOAT, sizeof(f32_data), f32_data))
            return 1;
        if (read_and_verify(f, "f64_nn", H5T_NATIVE_DOUBLE, sizeof(f64_data), f64_data))
            return 1;
        H5Fclose(f);
    }

    if (mode == MODE_BOTH) {
        remove(path);
    }
    printf("HDF5 SZIP compatibility check PASSED\n");
    return 0;
}
