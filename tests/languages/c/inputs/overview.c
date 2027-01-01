#include <stdint.h>
#include <stdio.h>

#define READY 0x8000u
#define TENTHS(raw) ((raw) & (READY - 1u))

struct probe {
    const char *label;
    uint16_t sample;
};

/* Clear the ready bit only after a successful write. */
void report(struct probe *sensor) {
    if (!(sensor->sample & READY))
        return;

    double degrees = TENTHS(sensor->sample) / 10.0;
    if (printf("%s: %.1f °C\n", sensor->label, degrees) >= 0)
        sensor->sample &= ~READY;
}

int main(void) {
    struct probe buoy;
    buoy.label = "Jetty";
    buoy.sample = READY | 215u;
    report(&buoy);
    return ferror(stdout);
}
