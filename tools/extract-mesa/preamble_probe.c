/* Runs mesa's gfx12 queue preamble and prints what it emits. The functions
 * are mesa's own, pasted verbatim by the extractor into bodies.c: radv's
 * `radv_emit_graphics` and `radv_emit_compute` (`radv_queue.c`), the
 * common preambles they call (`ac_cmdbuf.c`), the ge rings
 * (`ac_cmdbuf_cp.c`) and `ac_apply_cu_en`. What they call of radv and of
 * the pm4 builder is stubbed here to record.
 *
 * Output: "part <name>" before each part, then per write
 * "reg <byte offset> <value>", "regindex <byte offset> <value> <index>"
 * for an indexed sh register write, or "dw <value>" for a raw dword.
 * Inputs on argv: shader engines, render backends, the rings' address, and
 * ac_gpu_info.c's gfx12 attribute ring bytes per shader engine and position
 * and primitive export counts. */
#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>

#define BITFIELD_MASK(b) ((b) == 32 ? ~0u : (1u << (b)) - 1)
#define BITFIELD_BIT(b) (1u << (b))
#define BITFIELD64_MASK(b) ((b) == 64 ? ~0ull : (1ull << (b)) - 1)
#define ARRAY_SIZE(a) (sizeof(a) / sizeof((a)[0]))
#define UNREACHABLE(s) abort()
#include "amd_family.h"
#include "sid.h"

/* What of radeon_info the functions read; radv on gfx12 has no clear
 * state, and the address of 32-bit shaders is not ours to choose (0). */
struct radeon_info {
   enum amd_gfx_level gfx_level;
   enum radeon_family family;
   bool has_clear_state, discardable_allows_big_page;
   uint32_t max_se, max_render_backends, max_good_cu_per_sa, spi_cu_en;
   uint32_t address32_hi, pa_sc_tile_steering_override, pfp_fw_version;
   uint32_t attribute_ring_size_per_se, pos_ring_size_per_se, prim_ring_size_per_se;
   uint32_t pos_ring_offset, prim_ring_offset;
};
struct ac_preamble_state {
   uint64_t border_color_va;
   struct { bool cache_cb_gl2, cache_db_gl2; } gfx10;
   struct { uint32_t compute_dispatch_interleave; } gfx11;
};
enum gfx12_scope { gfx12_scope_cu, gfx12_scope_se, gfx12_scope_device, gfx12_scope_memory };
enum gfx12_load_temporal_hint {
   gfx12_load_regular_temporal, gfx12_load_non_temporal, gfx12_load_high_temporal,
   gfx12_load_last_use_discard, gfx12_load_near_non_temporal_far_regular_temporal,
   gfx12_load_near_regular_temporal_far_non_temporal,
   gfx12_load_near_non_temporal_far_high_temporal, gfx12_load_reserved,
};
enum gfx12_store_temporal_hint {
   gfx12_store_regular_temporal, gfx12_store_non_temporal, gfx12_store_high_temporal,
   gfx12_store_high_temporal_stay_dirty, gfx12_store_near_non_temporal_far_regular_temporal,
   gfx12_store_near_regular_temporal_far_non_temporal,
   gfx12_store_near_non_temporal_far_high_temporal, gfx12_store_near_non_temporal_far_writeback,
};
enum gfx12_speculative_data_read {
   gfx12_spec_read_auto, gfx12_spec_read_force_on, gfx12_spec_read_force_off,
};

static uint32_t fui(float f)
{
   uint32_t u;
   memcpy(&u, &f, 4);
   return u;
}

struct ac_pm4_state { const struct radeon_info *info; };
static struct ac_pm4_state the_pm4;
static struct ac_pm4_state *ac_pm4_create_sized(const struct radeon_info *info, bool debug,
                                                unsigned dw, bool compute_queue)
{
   the_pm4.info = info;
   return &the_pm4;
}
static void ac_pm4_set_reg(struct ac_pm4_state *pm4, unsigned reg, uint32_t val)
{
   printf("reg %u %u\n", reg, val);
}
static void ac_pm4_set_reg_custom(struct ac_pm4_state *pm4, unsigned reg, uint32_t val,
                                  unsigned opcode, unsigned idx)
{
   assert(opcode == PKT3_SET_SH_REG_INDEX);
   printf("regindex %u %u %u\n", reg + SI_SH_REG_OFFSET, val, idx);
}
static void ac_pm4_cmd_add(struct ac_pm4_state *pm4, uint32_t dw)
{
   printf("dw %u\n", dw);
}
#define ac_pm4_finalize(pm4) (void)0
#define ac_pm4_emit_commands(cs, pm4) (void)0
#define ac_pm4_free_state(pm4) (void)0

/* The command stream the ge rings write: a register run opened by
 * `ac_cmdbuf_set_ucfg_reg_seq` takes the dwords that follow. */
struct ac_cmdbuf { int unused; };
static unsigned seq_reg, seq_left;
#define ac_cmdbuf_begin(cs) (void)(cs)
#define ac_cmdbuf_end() (void)0
#define ac_cmdbuf_set_ucfg_reg_seq(reg, num) (seq_reg = (reg), seq_left = (num))
#define ac_cmdbuf_emit(v) emit(v)
static void emit(uint32_t v)
{
   if (seq_left) {
      printf("reg %u %u\n", seq_reg, v);
      seq_reg += 4;
      seq_left--;
   } else {
      printf("dw %u\n", v);
   }
}

/* radv, as far as the queue setup reads it: no register shadowing (radv
 * has no user queues), no border colour table, no trap handler. */
struct radv_physical_device { struct radeon_info info; };
struct radv_device {
   bool uses_shadow_regs;
   void *tma_bo, *trap_handler_shader;
   struct { void *bo; } border_color_data;
};
struct radv_cmd_stream { struct ac_cmdbuf *b; };
static struct radv_physical_device the_pdev;
#define radv_device_physical(d) (&the_pdev)
#define radv_buffer_get_va(bo) 0ull
#define radv_shader_get_va(s) 0ull

/* Each part announces itself; radv_emit_graphics calls the compute part
 * last, so the graphics part ends where it starts. */
#define ac_init_graphics_preamble_state(s, p) gfx12_init_graphics_preamble_state(s, p)
#define ac_init_compute_preamble_state(s, p) \
   (puts("part compute"), gfx12_init_compute_preamble_state(s, p))

#include "bodies.c"

int main(int argc, char **argv)
{
   if (argc != 7)
      return 2;
   uint64_t ring_va = strtoull(argv[3], 0, 0);
   struct radeon_info *info = &the_pdev.info;
   *info = (struct radeon_info){
      .gfx_level = GFX12,
      .family = CHIP_GFX1201,
      .max_se = strtoul(argv[1], 0, 0),
      .max_render_backends = strtoul(argv[2], 0, 0),
      .spi_cu_en = ~0u,
   };
   /* The sizes as ac_gpu_info.c works them: the attribute ring 64 KiB
    * aligned per shader engine, 16 bytes per position export and 4 per
    * primitive export, 32 aligned; the position ring follows the attribute
    * ring and the primitive ring the position ring, each 64 KiB aligned
    * over all pairs of shader engines. */
   info->attribute_ring_size_per_se = (strtoul(argv[4], 0, 0) + 0xffff) & ~0xffffu;
   info->pos_ring_size_per_se = (strtoul(argv[5], 0, 0) * 16 + 31) & ~31u;
   info->prim_ring_size_per_se = (strtoul(argv[6], 0, 0) * 4 + 31) & ~31u;
   uint32_t se2 = info->max_se * info->max_se;
   info->pos_ring_offset = info->attribute_ring_size_per_se * info->max_se;
   info->prim_ring_offset =
      info->pos_ring_offset + ((info->pos_ring_size_per_se * se2 + 0xffff) & ~0xffffu);

   struct radv_device dev = { 0 };
   struct radv_cmd_stream cs = { 0 };
   puts("part graphics");
   radv_emit_graphics(&dev, &cs);
   /* The ring's address must share address32_hi in mesa's assertion. */
   info->address32_hi = ring_va >> 32;
   puts("part ge_rings");
   ac_emit_cp_gfx11_ge_rings(0, info, ring_va, false);
   return 0;
}
