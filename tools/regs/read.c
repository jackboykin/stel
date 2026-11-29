/* Reads registers off a card, by no driver's leave. Each line of standard
 * input names one as a block's table does, the index of one of the block's
 * bases and a dword offset from it, then whatever else (its name); each is
 * printed back with the word the register bar holds there, or `-` where the
 * bar has no such place. The bases are the block's, as the card's discovery
 * table gives them.
 *
 * Which registers are safe to read is the caller's to know. A read the card
 * never answers (a lookup table's data port while its memory is powered
 * down, on a card whose firmware turned the register bus's timeouts off)
 * hangs the bus: every read after it waits out the pci completion timeout
 * and comes back all ones, until the card loses power. So the first read
 * that takes that long is the last: it is printed, and this fails.
 *   regs-read /sys/bus/pci/devices/<address>/resource5 <base>... < registers */
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <time.h>

/* A read the card answers takes microseconds; the completion timeout, a quarter second. */
#define HUNG_NS 50000000L

static long long now_ns(void)
{
	struct timespec t;

	clock_gettime(CLOCK_MONOTONIC, &t);
	return t.tv_sec * 1000000000LL + t.tv_nsec;
}

int main(int argc, char **argv)
{
	const volatile uint32_t *bar;
	char rest[256];
	unsigned long offset;
	unsigned int base;
	struct stat st;
	int fd;

	if (argc < 3) {
		fprintf(stderr, "usage: %s <register bar> <base>... < registers\n", argv[0]);
		return 2;
	}
	fd = open(argv[1], O_RDONLY);
	if (fd < 0 || fstat(fd, &st)) {
		perror(argv[1]);
		return 1;
	}
	bar = mmap(NULL, st.st_size, PROT_READ, MAP_SHARED, fd, 0);
	if (bar == MAP_FAILED) {
		perror("mmap");
		return 1;
	}
	while (scanf("%u %lx%255[^\n]", &base, &offset, rest) == 3) {
		unsigned long at;

		if (base >= (unsigned int)argc - 2) {
			fprintf(stderr, "no base %u was given\n", base);
			return 1;
		}
		at = strtoul(argv[2 + base], NULL, 0) + offset;
		if (at < (unsigned long)st.st_size / 4) {
			long long began = now_ns();
			uint32_t word = bar[at];
			long long took = now_ns() - began;

			printf("%u %#lx%s %08x\n", base, offset, rest, word);
			if (took > HUNG_NS) {
				fflush(stdout);
				fprintf(stderr, "%s took %lld ms: the register bus is hung\n", rest,
					took / 1000000);
				return 1;
			}
		} else {
			printf("%u %#lx%s -\n", base, offset, rest);
		}
	}
	return 0;
}
