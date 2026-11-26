/* Runs radv's format support on gfx12 and prints, per Vulkan format, what
 * mesa's own code says of it. The functions are mesa's, pasted verbatim by
 * the extractor into bodies.c: radv_formats.c from its first function to
 * `radv_physical_device_get_format_properties`, the format description
 * table and the u_format.c and vk_format.c functions they reach, and
 * ac_formats.c whole. What they call of radv is stubbed here.
 *
 * The formats asked about come as `ASKED`, an X-macro list the extractor
 * writes into asked.h. Output, one line per format:
 * "<vk format name> <linear> <optimal> <buffer> <cb format> <cb number type>
 *  <cb swap> <blendable> <db format> <stencil>", the features as
 * VkFormatFeatureFlags2, the colour-buffer fields -1 when the format is not
 * a colour target, the depth format -1 when it is not a depth format. */
#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#include "radv_formats.h"
#include "ac_formats.h"
#include "ac_gpu_info.h"
#include "sid.h"

/* radv, as far as format support reads it. Every stub answers what leaves
 * out an optional queue or feature, which only ever adds extension bits:
 * no compute or transfer queue (queue-family copy bits), no host image
 * copy, no acceleration structures, no video, no texture compression
 * emulation (no ETC or ASTC format is asked about). */
struct radv_physical_device {
   struct radeon_info info;
   bool emulate_etc2, emulate_astc, video_decode_enabled, video_encode_enabled;
   int enc_hw_ver;
};
#define RADV_VIDEO_ENC_HW_5 5
static bool radv_compute_queue_enabled(const struct radv_physical_device *p) { return false; }
static bool radv_transfer_queue_enabled(const struct radv_physical_device *p) { return false; }
static bool radv_host_image_copy_enabled(const struct radv_physical_device *p) { return false; }
static bool vk_acceleration_struct_vtx_format_supported(VkFormat f) { return false; }
static VkFormat vk_texcompress_etc2_emulation_format(VkFormat f) { return VK_FORMAT_UNDEFINED; }
static VkFormat vk_texcompress_astc_emulation_format(VkFormat f) { return VK_FORMAT_UNDEFINED; }

/* gen_enum_to_str.py's extension numbers, as the formats they add say. */
#define _VK_KHR_sampler_ycbcr_conversion_number VK_ENUM_EXTENSION(VK_FORMAT_G8B8G8R8_422_UNORM)
#define _VK_EXT_ycbcr_2plane_444_formats_number \
   VK_ENUM_EXTENSION(VK_FORMAT_G8_B8R8_2PLANE_444_UNORM_EXT)

#include "bodies.c"
#include "asked.h"

int main(void)
{
   struct radv_physical_device pdev = {
      .info = { .gfx_level = GFX12, .family = CHIP_GFX1201 },
   };
   static const VkFormat asked[] = {
#define X(f) f,
      ASKED
#undef X
   };
   static const char *names[] = {
#define X(f) #f,
      ASKED
#undef X
   };
   for (unsigned i = 0; i < sizeof(asked) / sizeof(asked[0]); i++) {
      VkFormat vk = asked[i];
      VkFormatProperties3 p = { 0 };
      radv_physical_device_get_format_properties(&pdev, vk, &p);
      const struct util_format_description *desc = radv_format_description(vk);
      long cb = -1, ntype = -1, swap = -1, blend = -1, db = -1, stencil = 0;
      if (!vk_format_is_depth_or_stencil(vk) && radv_is_colorbuffer_format_supported(&pdev, vk)) {
         cb = ac_get_cb_format(GFX12, desc->format);
         ntype = ac_get_cb_number_type(desc->format);
         swap = ac_translate_colorswap(GFX12, desc->format, false);
         blend = radv_is_colorbuffer_format_blendable(&pdev, vk);
      }
      if (vk_format_has_depth(vk))
         db = ac_translate_dbformat(desc->format);
      stencil = vk_format_has_stencil(vk);
      printf("%s %llu %llu %llu %ld %ld %ld %ld %ld %ld\n", names[i],
             (unsigned long long)p.linearTilingFeatures,
             (unsigned long long)p.optimalTilingFeatures,
             (unsigned long long)p.bufferFeatures, cb, ntype, swap, blend, db, stencil);
   }
   return 0;
}
