/* Runs radv's gfx12 translations of draw state and prints what they give.
 * The functions are mesa's, pasted verbatim by the extractor into bodies.c:
 * the translations in radv_pipeline_graphics.h (topology, polygon mode,
 * stencil op, logic op, blend function and factor), radv_cmd_buffer.c's
 * index type and primitive restart index, radv_blend_remove_dst and
 * radv_translate_blend_equation, and radv_init_image_properties.
 *
 * The extractor writes asked.h: `translations()`, which prints each
 * translation of each enumerant asked, and the blend factors and
 * operations as `FACTORS` and `OPS`. Output:
 * "map <name> <vk enumerant> <value>" per enumerant;
 * "blend same <cb_blend_control>" per (op, src, dst) in order, alpha equal
 * to colour; "blend alpha <cb_blend_control>" per (op, src, dst) of alpha,
 * colour fixed at (ADD, ONE, ZERO);
 * "image <max width> <max height> <max depth> <max array layers>";
 * "limit <VkPhysicalDeviceLimits field> <value>..." per limit asked. */
#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#include <vulkan/vulkan_core.h>

#define UNREACHABLE(s) abort()
/* radv's own topology for its internal rectangles (`vk_internal_exts.h`),
 * which no application can name. */
#define VK_PRIMITIVE_TOPOLOGY_META_RECT_LIST_MESA (VkPrimitiveTopology)11
#define ALWAYS_INLINE inline
#include "amd_family.h"
#include "sid.h"

struct radv_physical_device {
   struct { enum amd_gfx_level gfx_level; } info;
   struct { struct { uint32_t width, height, depth; } max_dims; uint32_t max_array_layers; } image_props;
};

#include "bodies.c"
#include "asked.h"

static const VkBlendFactor factors[] = { FACTORS };
static const VkBlendOp ops[] = { OPS };
#define N(a) (sizeof(a) / sizeof((a)[0]))

int main(void)
{
   struct radv_physical_device pdev = { .info = { .gfx_level = GFX12 } };
   uint32_t cb, sx;

   translations();

   for (unsigned o = 0; o < N(ops); o++)
      for (unsigned s = 0; s < N(factors); s++)
         for (unsigned d = 0; d < N(factors); d++) {
            radv_translate_blend_equation(&pdev, ops[o], factors[s], factors[d], ops[o], factors[s],
                                          factors[d], &cb, &sx);
            printf("blend same %u\n", cb);
         }
   for (unsigned o = 0; o < N(ops); o++)
      for (unsigned s = 0; s < N(factors); s++)
         for (unsigned d = 0; d < N(factors); d++) {
            radv_translate_blend_equation(&pdev, VK_BLEND_OP_ADD, VK_BLEND_FACTOR_ONE,
                                          VK_BLEND_FACTOR_ZERO, ops[o], factors[s], factors[d], &cb,
                                          &sx);
            printf("blend alpha %u\n", cb);
         }

   radv_init_image_properties(&pdev);
   limits(&pdev);
   printf("image %u %u %u %u\n", pdev.image_props.max_dims.width, pdev.image_props.max_dims.height,
          pdev.image_props.max_dims.depth, pdev.image_props.max_array_layers);
   return 0;
}
