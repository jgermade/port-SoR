// Gives the YM2612 of ymfm the lines of a file, `REGISTER VALUE` or `SAMPLES`, in hexadecimal, and prints its samples, as
// `port-sor-viewer chip`. tools/compare_chip.sh builds it.
#include <cstdio>
#include <cstring>

#include "ymfm_opn.h"

// ymfm leaves the timers to who uses it. Here they advance after each sample.
struct Timers : ymfm::ymfm_interface {
    int32_t left[2] = {-1, -1};
    void ymfm_set_timer(uint32_t number, int32_t clocks) override { left[number] = clocks; }
    void advance() {
        for (uint32_t number = 0; number < 2; number++) {
            if (left[number] < 0) continue;
            left[number] -= 144;
            if (left[number] > 0) continue;
            left[number] = -1;
            m_engine->engine_timer_expired(number);
        }
    }
};

int main(int argc, char **argv) {
    FILE *file = argc == 2 ? fopen(argv[1], "r") : nullptr;
    if (!file) return 1;
    Timers timers;
    ymfm::ym2612 chip(timers);
    chip.reset();
    char line[64];
    while (fgets(line, sizeof line, file)) {
        unsigned a, b;
        int count = sscanf(line, "%x %x", &a, &b);
        if (count == 2) {
            chip.write(a >> 8 & 1 ? 2 : 0, a & 0xFF);
            chip.write(a >> 8 & 1 ? 3 : 1, b);
        }
        for (unsigned i = 0; count == 1 && i < a; i++) {
            ymfm::ym2612::output_data out;
            chip.generate(&out, 1);
            timers.advance();
            printf("%d %d\n", out.data[0], out.data[1]);
        }
    }
}
