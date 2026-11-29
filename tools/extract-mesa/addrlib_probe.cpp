// Runs mesa's own addrlib for gfx12 over surface cases read from stdin, one
// per line: swizzle mode, bytes per element, width, height, layers (depth
// for 3d), levels, resource type, samples, and what the surface holds (0
// colour, 1 depth, 2 stencil); then a count of texels, and for each its
// level, slice, x, y and sample.
// For each it prints the surface's size, slice size (one layer's mip chain),
// alignment and first mip level in the tail, then each level's offset in the
// slice, pitch and height in elements. The offset is where the hardware finds
// the level (its macro block offset and offset in the tail, as mesa reads
// them for sparse images): for a 3d surface on a 2d swizzle mode every slice
// holds a whole chain, which addrlib's own `offset` (levels one after the
// other, each with all its slices) does not describe.
//
// Inputs are set as mesa's gfx12_compute_surface sets them, including its
// 256-byte custom pitch for single-level, single-layer, single-sample 2d
// linear colour images. Sizes and offsets do not depend on the gpu's
// GB_ADDR_CONFIG, so none is given.

#include <cstdio>
#include <cstdlib>
#include <cstring>

#include "addrinterface.h"
#include "amdgpu_asic_addr.h"
#include "addrlib.h" // CIASICIDGFXENGINE_ARCTICISLAND

static void *alloc_sys_mem(const ADDR_ALLOCSYSMEM_INPUT *in)
{
	return malloc(in->sizeInBytes);
}
static ADDR_E_RETURNCODE free_sys_mem(const ADDR_FREESYSMEM_INPUT *in)
{
	free(in->pVirtAddr);
	return ADDR_OK;
}

int main()
{
	ADDR_CREATE_INPUT ci = {};
	ADDR_CREATE_OUTPUT co = {};
	ci.size = sizeof(ci);
	co.size = sizeof(co);
	ci.chipEngine = CIASICIDGFXENGINE_ARCTICISLAND;
	ci.chipFamily = FAMILY_NV4;
	ci.chipRevision = 0x50; // the start of AMDGPU_GFX1201_RANGE
	ci.callbacks.allocSysMem = alloc_sys_mem;
	ci.callbacks.freeSysMem = free_sys_mem;
	if (AddrCreate(&ci, &co) != ADDR_OK) {
		fprintf(stderr, "AddrCreate failed\n");
		return 1;
	}
	unsigned mode, bpe, w, h, layers, levels, rsrc, samples, holds, texels;
	while (scanf("%u %u %u %u %u %u %u %u %u %u", &mode, &bpe, &w, &h, &layers, &levels, &rsrc,
		     &samples, &holds, &texels) == 10) {
		ADDR3_COMPUTE_SURFACE_INFO_INPUT in = {};
		ADDR3_COMPUTE_SURFACE_INFO_OUTPUT out = {};
		ADDR3_MIP_INFO mips[16] = {};
		in.size = sizeof(in);
		out.size = sizeof(out);
		out.pMipInfo = mips;
		in.swizzleMode = (Addr3SwizzleMode)mode;
		in.resourceType = (AddrResourceType)rsrc;
		in.flags.depth = holds == 1;
		in.flags.stencil = holds == 2;
		in.bpp = bpe * 8;
		in.width = w;
		in.height = h;
		in.numSlices = layers;
		in.numMipLevels = levels;
		in.numSamples = samples;
		if (mode == ADDR3_LINEAR && rsrc == ADDR_RSRC_TEX_2D && layers == 1 &&
		    levels == 1 && samples == 1 && holds == 0)
			in.pitchInElement = (w + 256 / bpe - 1) / (256 / bpe) * (256 / bpe);
		if (Addr3ComputeSurfaceInfo(co.hLib, &in, &out) != ADDR_OK) {
			fprintf(stderr,
				"Addr3ComputeSurfaceInfo failed: %u %u %u %u %u %u %u %u %u\n",
				mode, bpe, w, h, layers, levels, rsrc, samples, holds);
			return 1;
		}
		printf("%u %u %u %u %u %u %u %u %u %llu %llu %u %u", mode, bpe, w, h, layers,
		       levels, rsrc, samples, holds, (unsigned long long)out.surfSize,
		       (unsigned long long)out.sliceSize, out.baseAlign, out.firstMipIdInTail);
		for (unsigned i = 0; i < levels; i++)
			printf(" %llu %u %u",
			       (unsigned long long)(mips[i].macroBlockOffset +
						    mips[i].mipTailOffset),
			       mips[i].pitch, mips[i].height);
		for (unsigned i = 0; i < texels; i++) {
			ADDR3_COMPUTE_SURFACE_ADDRFROMCOORD_INPUT at = {};
			ADDR3_COMPUTE_SURFACE_ADDRFROMCOORD_OUTPUT is = {};
			at.size = sizeof(at);
			is.size = sizeof(is);
			if (scanf("%u %u %u %u %u", &at.mipId, &at.slice, &at.x, &at.y,
				  &at.sample) != 5)
				return 1;
			at.swizzleMode = in.swizzleMode;
			at.flags = in.flags;
			at.resourceType = in.resourceType;
			at.bpp = in.bpp;
			at.unAlignedDims.width = w;
			at.unAlignedDims.height = h;
			at.unAlignedDims.depth = layers;
			at.numMipLevels = levels;
			at.numSamples = samples;
			at.pitchInElement = in.pitchInElement;
			if (Addr3ComputeSurfaceAddrFromCoord(co.hLib, &at, &is) != ADDR_OK)
				printf(" -1");
			else
				printf(" %llu", (unsigned long long)is.addr);
		}
		printf("\n");
	}
	AddrDestroy(co.hLib);
	return 0;
}
