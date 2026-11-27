/* Writes navi 48's discovery table to stdout, laid out by linux's own
 * discovery.h, so the tests and the card-free hosts read a table no parser
 * of ours shaped. The gate checks the output matches navi48-discovery.bin:
 *
 *   cc -I <linux>/drivers/gpu/drm/amd/include core/testdata/navi48-discovery.c
 *
 * It holds the two tables the core reads, ip discovery and gc info, with the
 * card's own versions and values. The ip list is what amdgpu's sysfs
 * ip_discovery reports, in the card's order; sysfs leaves out variants, so
 * the one nonzero variant is the card's table's.
 */
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

/* What discovery.h takes from the kernel's headers. */
#define LITTLEENDIAN_CPU
#define __counted_by(n)
#define __packed __attribute__((packed))
#define DECLARE_FLEX_ARRAY(T, n)                                                                   \
	struct {                                                                                   \
		struct {                                                                           \
		} __empty_##n;                                                                     \
		T n[];                                                                             \
	}
#include "discovery.h"

/* hw_id, instance, major, minor, revision, variant, sub_revision, then the
 * number of bases and the bases. */
static const uint32_t ips[][8 + 15] = {
	{35, 0, 4, 1, 0, 0, 0, 2, 0xc00, 0x2408c00},
	{6, 0, 14, 0, 2, 0, 0, 2, 0x16c00, 0x2401800},
	{6, 1, 14, 0, 2, 0, 0, 2, 0x16e00, 0x2401c00},
	{6, 2, 14, 0, 2, 0, 0, 2, 0x17000, 0x2402000},
	{6, 3, 14, 0, 2, 0, 0, 2, 0x17200, 0x2402400},
	{6, 4, 14, 0, 2, 0, 0, 2, 0x1b000, 0x242d800},
	{6, 5, 14, 0, 2, 0, 0, 2, 0x1b200, 0x242dc00},
	{6, 6, 14, 0, 2, 0, 0, 2, 0x1b400, 0x242e000},
	{6, 7, 14, 0, 2, 0, 0, 2, 0x1b600, 0x242e400},
	{6, 8, 14, 0, 2, 0, 0, 2, 0x1bc00, 0x2433c00},
	{36, 0, 3, 0, 0, 0, 0, 2, 0x1c0, 0x2409000},
	{271, 0, 4, 1, 0, 0, 0, 5, 0x12, 0xc0, 0x34c0, 0x9000, 0x2403c00},
	{273, 0, 1, 0, 3, 0, 0, 2, 0x2458400, 0x7e00300},
	{46, 0, 4, 15, 1, 0, 0, 5, 0x7000, 0xc00000, 0x240b800, 0x7c00000, 0x12400000},
	{37, 0, 5, 0, 0, 0, 0, 2, 0x580, 0x2409400},
	{49, 0, 2, 0, 0, 0, 0, 3, 0x5a0, 0xb80000, 0x240c400},
	{272, 0, 127, 127, 63, 0, 0, 1, 0x2404000},
	{5, 0, 14, 0, 2, 0, 0, 2, 0x17400, 0x2401400},
	{11, 0, 12, 0, 1, 0, 0, 4, 0x1260, 0xa000, 0x1c000, 0x2402c00},
	{274, 0, 127, 127, 63, 0, 0, 2, 0x4c0000, 0x2404800},
	{41, 0, 7, 0, 0, 0, 0, 2, 0xf20, 0x240a400},
	{91, 0, 7, 0, 1, 0, 0, 2, 0x11400, 0x2456800},
	{34, 0, 4, 1, 0, 0, 0, 2, 0x1a000, 0x2408800},
	{255,	   0,	      14,	 0,	    3,	       0,	  0,	    15,
	 0x16000,  0x16200,   0x1ce00,	 0xdc0000,  0xe00000,  0xe40000,  0xe80000, 0xec0000,
	 0xf00000, 0x2400400, 0x243fc00, 0x244d400, 0x3200000, 0x3240000, 0x3280000},
	{1,	   0,	      14,	 0,	    3,	       0,	  0,	    15,
	 0x16000,  0x16200,   0x1ce00,	 0xdc0000,  0xe00000,  0xe40000,  0xe80000, 0xec0000,
	 0xf00000, 0x2400400, 0x243fc00, 0x244d400, 0x3200000, 0x3240000, 0x3280000},
	{108, 0, 6, 3, 1, 0, 0, 6, 0, 0x14, 0xd20, 0x10400, 0x241b000, 0x4040000},
	{40, 0, 7, 0, 0, 0, 0, 2, 0x10a0, 0x240a000},
	{70, 0, 6, 1, 0, 0, 0, 3, 0x2411800, 0x68c0000, 0x20000000},
	{10, 0, 9, 0, 0, 0, 0, 0},
	{42, 0, 7, 0, 1, 0, 0, 4, 0x1260, 0xa000, 0x1c000, 0x2402c00},
	{43, 0, 7, 0, 1, 0, 0, 4, 0x1260, 0xa000, 0x1c000, 0x2402c00},
	{282, 0, 14, 0, 2, 0, 0, 1, 0xbc0000},
	{4, 0, 14, 0, 2, 0, 0, 4, 0x16800, 0x16a00, 0x2401000, 0x3440000},
	{128, 0, 2, 3, 0, 0, 0, 3, 0xea0, 0x500000, 0x2420000},
	{3, 0, 14, 0, 2, 0, 0, 2, 0x16600, 0x2400c00},
	{150, 0, 8, 14, 0, 0, 0, 3, 0x14000, 0x2d6000, 0x2425800},
	{150, 1, 8, 14, 0, 0, 0, 3, 0x54000, 0x316000, 0x2425c00},
	{150, 2, 8, 14, 0, 0, 0, 3, 0x94000, 0x356000, 0x2426000},
	{150, 3, 8, 14, 0, 0, 0, 3, 0xd4000, 0x396000, 0x2426400},
	{150, 4, 8, 14, 0, 0, 0, 3, 0x114000, 0x3d6000, 0x2426800},
	{150, 5, 8, 14, 0, 0, 0, 3, 0x154000, 0x680000, 0x2426c00},
	{150, 6, 8, 14, 0, 0, 0, 3, 0x194000, 0x6c0000, 0x2427000},
	{150, 7, 8, 14, 0, 0, 0, 3, 0x1d4000, 0x700000, 0x2427400},
	{12, 0, 5, 0, 0, 2, 0, 2, 0x7800, 0x7e00},
	{293, 0, 1, 0, 0, 0, 0, 2, 0x2458000, 0x7e00200},
	{286, 0, 5, 0, 0, 0, 0, 1, 0x2403000},
};

static const struct gc_info_v1_3 gc = {
	.header = {GC_TABLE_ID, 1, 3, sizeof(struct gc_info_v1_3)},
	.gc_num_se = 4,
	.gc_num_wgp0_per_sa = 4,
	.gc_num_wgp1_per_sa = 0,
	.gc_num_rb_per_se = 4,
	.gc_num_gl2c = 32,
	.gc_num_gprs = 1536,
	.gc_num_max_gs_thds = 32,
	.gc_gs_table_depth = 32,
	.gc_gsprim_buff_depth = 1792,
	.gc_parameter_cache_depth = 256,
	.gc_double_offchip_lds_buffer = 64,
	.gc_wave_size = 32,
	.gc_max_waves_per_simd = 16,
	.gc_max_scratch_slots_per_cu = 32,
	.gc_lds_size = 64,
	.gc_num_sc_per_se = 1,
	.gc_num_sa_per_se = 2,
	.gc_num_packer_per_sc = 4,
	.gc_num_gl2a = 4,
	.gc_num_tcp_per_sa = 8,
	.gc_num_sdp_interface = 36,
	.gc_num_tcps = 64,
	.gc_num_tcp_per_wpg = 2,
	.gc_tcp_l1_size = 32,
	.gc_num_sqc_per_wgp = 1,
	.gc_l1_instruction_cache_size_per_sqc = 32,
	.gc_l1_data_cache_size_per_sqc = 16,
	.gc_gl1c_per_sa = 4,
	.gc_gl1c_size_per_instance = 64,
	.gc_gl2c_per_gpu = 8192,
	.gc_tcp_size_per_cu = 32,
	.gc_tcp_cache_line_size = 128,
	.gc_instruction_cache_size_per_sqc = 32,
	.gc_instruction_cache_line_size = 128,
	.gc_scalar_data_cache_size_per_sqc = 16,
	.gc_scalar_data_cache_line_size = 64,
	.gc_tcc_size = 1024,
	.gc_tcc_cache_line_size = 256,
};

static uint8_t bin[1 << 12];

static uint16_t sum(size_t at, size_t len)
{
	uint16_t s = 0;
	for (size_t i = at; i < at + len; i++)
		s += bin[i];
	return s;
}

int main(void)
{
	binary_header *h = (binary_header *)bin;
	ip_discovery_header *ih = (ip_discovery_header *)(bin + sizeof *h);
	size_t at = sizeof *h + sizeof *ih;
	size_t n = sizeof ips / sizeof ips[0];

	*ih = (ip_discovery_header){
		.signature = DISCOVERY_TABLE_SIGNATURE,
		.version = 3,
		.id = 0x66c5df74,
		.num_dies = 1,
		.die_info = {{0, at}},
	};
	*(die_header *)(bin + at) = (die_header){0, n};
	at += sizeof(die_header);
	for (size_t i = 0; i < n; i++) {
		const uint32_t *e = ips[i];
		uint8_t bases = e[7];
		ip_v3 *ip = (ip_v3 *)(bin + at);
		*ip = (ip_v3){e[0], e[1], bases, e[2], e[3], e[4], e[6], e[5]};
		memcpy(ip->base_address, &e[8], bases * sizeof(uint32_t));
		at += sizeof *ip + bases * sizeof(uint32_t);
	}
	ih->size = at - sizeof *h;

	memcpy(bin + at, &gc, sizeof gc);
	size_t gc_at = at;
	at += sizeof gc;

	h->binary_signature = BINARY_SIGNATURE;
	h->version_major = 1;
	h->version_minor = 3;
	h->binary_size = at;
	h->table_list[IP_DISCOVERY] =
		(table_info){sizeof *h, sum(sizeof *h, ih->size), ih->size, 0};
	h->table_list[GC] = (table_info){gc_at, sum(gc_at, sizeof gc), sizeof gc, 0};
	size_t body = offsetof(binary_header, binary_checksum) + sizeof h->binary_checksum;
	h->binary_checksum = sum(body, at - body);
	return fwrite(bin, 1, at, stdout) != at;
}
