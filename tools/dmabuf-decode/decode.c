/* dmabuf-decode <stream>: decodes as firefox does, through dma-bufs. */
#define _GNU_SOURCE
#include <drm_fourcc.h>
#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/hwcontext.h>
#include <libavutil/hwcontext_drm.h>
#include <libavutil/hwcontext_vulkan.h>
#include <libavutil/imgutils.h>
#include <libavutil/md5.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static PFN_vkGetDeviceProcAddr GetDeviceProcAddr;
static PFN_vkGetPhysicalDeviceMemoryProperties GetPhysicalDeviceMemoryProperties;
static PFN_vkGetPhysicalDeviceFormatProperties2 GetPhysicalDeviceFormatProperties2;
static PFN_vkCreateImage CreateImage;
static PFN_vkDestroyImage DestroyImage;
static PFN_vkGetImageMemoryRequirements GetImageMemoryRequirements;
static PFN_vkAllocateMemory AllocateMemory;
static PFN_vkFreeMemory FreeMemory;
static PFN_vkBindImageMemory BindImageMemory;
static PFN_vkCreateBuffer CreateBuffer;
static PFN_vkDestroyBuffer DestroyBuffer;
static PFN_vkGetBufferMemoryRequirements GetBufferMemoryRequirements;
static PFN_vkBindBufferMemory BindBufferMemory;
static PFN_vkMapMemory MapMemory;
static PFN_vkGetMemoryFdPropertiesKHR GetMemoryFdPropertiesKHR;
static PFN_vkCreateCommandPool CreateCommandPool;
static PFN_vkAllocateCommandBuffers AllocateCommandBuffers;
static PFN_vkBeginCommandBuffer BeginCommandBuffer;
static PFN_vkEndCommandBuffer EndCommandBuffer;
static PFN_vkCmdPipelineBarrier CmdPipelineBarrier;
static PFN_vkCmdCopyImageToBuffer CmdCopyImageToBuffer;
static PFN_vkCreateFence CreateFence;
static PFN_vkWaitForFences WaitForFences;
static PFN_vkResetFences ResetFences;
static PFN_vkQueueSubmit QueueSubmit;
static PFN_vkGetDeviceQueue GetDeviceQueue;
static PFN_vkWaitSemaphores WaitSemaphores;

static AVVulkanDeviceContext *vk;
static uint32_t family, host_memory = ~0u;
static VkQueue queue;
static VkCommandBuffer cmd;
static VkFence fence;
static uint64_t modifiers[16];
static VkImageDrmFormatModifierListCreateInfoEXT listed = {
	.sType = VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_LIST_CREATE_INFO_EXT,
	.pDrmFormatModifiers = modifiers,
};
static VkImageFormatListCreateInfo viewed = {
	.sType = VK_STRUCTURE_TYPE_IMAGE_FORMAT_LIST_CREATE_INFO,
	.viewFormatCount = 1,
};

static void die(const char *what, int r)
{
	fprintf(stderr, "dmabuf-decode: %s: %d\n", what, r);
	exit(2);
}

static void ok(VkResult r, const char *what)
{
	if (r != VK_SUCCESS)
		die(what, r);
}

static PFN_vkVoidFunction need(PFN_vkVoidFunction f, const char *name)
{
	if (!f)
		die(name, 0);
	return f;
}

static void open_vulkan(AVBufferRef *ref)
{
	vk = ((AVHWDeviceContext *)ref->data)->hwctx;
#define INSTANCE_LOAD(name)                                                                        \
	name = (PFN_vk##name)need(vk->get_proc_addr(vk->inst, "vk" #name), #name)
	INSTANCE_LOAD(GetDeviceProcAddr);
	INSTANCE_LOAD(GetPhysicalDeviceMemoryProperties);
	INSTANCE_LOAD(GetPhysicalDeviceFormatProperties2);
#define DEVICE_LOAD(name)                                                                          \
	name = (PFN_vk##name)need(GetDeviceProcAddr(vk->act_dev, "vk" #name), #name)
	DEVICE_LOAD(CreateImage);
	DEVICE_LOAD(DestroyImage);
	DEVICE_LOAD(GetImageMemoryRequirements);
	DEVICE_LOAD(AllocateMemory);
	DEVICE_LOAD(FreeMemory);
	DEVICE_LOAD(BindImageMemory);
	DEVICE_LOAD(CreateBuffer);
	DEVICE_LOAD(DestroyBuffer);
	DEVICE_LOAD(GetBufferMemoryRequirements);
	DEVICE_LOAD(BindBufferMemory);
	DEVICE_LOAD(MapMemory);
	DEVICE_LOAD(GetMemoryFdPropertiesKHR);
	DEVICE_LOAD(CreateCommandPool);
	DEVICE_LOAD(AllocateCommandBuffers);
	DEVICE_LOAD(BeginCommandBuffer);
	DEVICE_LOAD(EndCommandBuffer);
	DEVICE_LOAD(CmdPipelineBarrier);
	DEVICE_LOAD(CmdCopyImageToBuffer);
	DEVICE_LOAD(CreateFence);
	DEVICE_LOAD(WaitForFences);
	DEVICE_LOAD(ResetFences);
	DEVICE_LOAD(QueueSubmit);
	DEVICE_LOAD(GetDeviceQueue);
	DEVICE_LOAD(WaitSemaphores);
	int q = 0;
	VkQueueFlags copies = VK_QUEUE_GRAPHICS_BIT | VK_QUEUE_COMPUTE_BIT | VK_QUEUE_TRANSFER_BIT;
	while (q < vk->nb_qf && !(vk->qf[q].flags & copies))
		q++;
	if (q == vk->nb_qf)
		die("no queue copies", 0);
	family = vk->qf[q].idx;
	GetDeviceQueue(vk->act_dev, family, 0, &queue);
	VkCommandPoolCreateInfo pool_info = {
		.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO,
		.flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT,
		.queueFamilyIndex = family,
	};
	VkCommandPool pool;
	ok(CreateCommandPool(vk->act_dev, &pool_info, NULL, &pool), "pool");
	VkCommandBufferAllocateInfo cmd_info = {
		.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO,
		.commandPool = pool,
		.level = VK_COMMAND_BUFFER_LEVEL_PRIMARY,
		.commandBufferCount = 1,
	};
	ok(AllocateCommandBuffers(vk->act_dev, &cmd_info, &cmd), "commands");
	VkFenceCreateInfo fence_info = {.sType = VK_STRUCTURE_TYPE_FENCE_CREATE_INFO};
	ok(CreateFence(vk->act_dev, &fence_info, NULL, &fence), "fence");
	VkPhysicalDeviceMemoryProperties m;
	GetPhysicalDeviceMemoryProperties(vk->phys_dev, &m);
	VkMemoryPropertyFlags want =
		VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
	for (uint32_t t = m.memoryTypeCount; t--;)
		if ((m.memoryTypes[t].propertyFlags & want) == want)
			host_memory = t;
	if (host_memory == ~0u)
		die("no memory type is host-visible and coherent", 0);
}

static void list_modifiers(void)
{
	VkDrmFormatModifierPropertiesEXT offered[16];
	VkDrmFormatModifierPropertiesListEXT list = {
		.sType = VK_STRUCTURE_TYPE_DRM_FORMAT_MODIFIER_PROPERTIES_LIST_EXT,
		.drmFormatModifierCount = 16,
		.pDrmFormatModifierProperties = offered,
	};
	VkFormatProperties2 props = {
		.sType = VK_STRUCTURE_TYPE_FORMAT_PROPERTIES_2,
		.pNext = &list,
	};
	GetPhysicalDeviceFormatProperties2(vk->phys_dev, VK_FORMAT_G8_B8R8_2PLANE_420_UNORM,
					   &props);
	VkFormatFeatureFlags copies =
		VK_FORMAT_FEATURE_TRANSFER_SRC_BIT | VK_FORMAT_FEATURE_TRANSFER_DST_BIT;
	for (uint32_t k = 0; k < list.drmFormatModifierCount; k++)
		if ((offered[k].drmFormatModifierTilingFeatures & copies) == copies)
			modifiers[listed.drmFormatModifierCount++] = offered[k].drmFormatModifier;
	if (!listed.drmFormatModifierCount)
		die("no modifier of nv12 copies both ways", 0);
}

static enum AVPixelFormat get_format(AVCodecContext *avctx, const enum AVPixelFormat *formats)
{
	while (*formats != AV_PIX_FMT_NONE && *formats != AV_PIX_FMT_VULKAN)
		formats++;
	AVBufferRef *ref = NULL;
	if (*formats != AV_PIX_FMT_VULKAN ||
	    avcodec_get_hw_frames_parameters(avctx, avctx->hw_device_ctx, AV_PIX_FMT_VULKAN, &ref) <
		    0)
		return AV_PIX_FMT_NONE;
	AVVulkanFramesContext *frames = ((AVHWFramesContext *)ref->data)->hwctx;
	frames->tiling = VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT;
	frames->usage = VK_IMAGE_USAGE_TRANSFER_SRC_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT |
			VK_IMAGE_USAGE_VIDEO_DECODE_DST_BIT_KHR;
	frames->nb_layers = 1;
	viewed.pViewFormats = frames->format;
	viewed.pNext = frames->create_pnext;
	listed.pNext = &viewed;
	frames->create_pnext = &listed;
	if (av_hwframe_ctx_init(ref) < 0) {
		av_buffer_unref(&ref);
		return AV_PIX_FMT_NONE;
	}
	avctx->hw_frames_ctx = ref;
	return AV_PIX_FMT_VULKAN;
}

static void read_layer(int fd, uint64_t modifier, VkFormat format, uint32_t width, uint32_t height,
		       uint32_t bytes, uint64_t offset, uint64_t pitch, uint8_t *out)
{
	VkDevice dev = vk->act_dev;
	VkSubresourceLayout plane = {.offset = offset, .rowPitch = pitch};
	VkImageDrmFormatModifierExplicitCreateInfoEXT explicit = {
		.sType = VK_STRUCTURE_TYPE_IMAGE_DRM_FORMAT_MODIFIER_EXPLICIT_CREATE_INFO_EXT,
		.drmFormatModifier = modifier,
		.drmFormatModifierPlaneCount = 1,
		.pPlaneLayouts = &plane,
	};
	VkExternalMemoryImageCreateInfo external = {
		.sType = VK_STRUCTURE_TYPE_EXTERNAL_MEMORY_IMAGE_CREATE_INFO,
		.pNext = &explicit,
		.handleTypes = VK_EXTERNAL_MEMORY_HANDLE_TYPE_DMA_BUF_BIT_EXT,
	};
	VkImageCreateInfo image_info = {
		.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO,
		.pNext = &external,
		.imageType = VK_IMAGE_TYPE_2D,
		.format = format,
		.extent = {width, height, 1},
		.mipLevels = 1,
		.arrayLayers = 1,
		.samples = VK_SAMPLE_COUNT_1_BIT,
		.tiling = VK_IMAGE_TILING_DRM_FORMAT_MODIFIER_EXT,
		.usage = VK_IMAGE_USAGE_TRANSFER_SRC_BIT,
	};
	VkImage image;
	ok(CreateImage(dev, &image_info, NULL, &image), "importing a layer");
	VkMemoryRequirements need;
	GetImageMemoryRequirements(dev, image, &need);
	VkMemoryFdPropertiesKHR fd_props = {
		.sType = VK_STRUCTURE_TYPE_MEMORY_FD_PROPERTIES_KHR,
	};
	ok(GetMemoryFdPropertiesKHR(dev, VK_EXTERNAL_MEMORY_HANDLE_TYPE_DMA_BUF_BIT_EXT, fd,
				    &fd_props),
	   "the dma-buf's memory types");
	uint32_t types = need.memoryTypeBits & fd_props.memoryTypeBits;
	VkImportMemoryFdInfoKHR import = {
		.sType = VK_STRUCTURE_TYPE_IMPORT_MEMORY_FD_INFO_KHR,
		.handleType = VK_EXTERNAL_MEMORY_HANDLE_TYPE_DMA_BUF_BIT_EXT,
		.fd = dup(fd),
	};
	VkMemoryAllocateInfo alloc = {
		.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
		.pNext = &import,
		.allocationSize = need.size,
		.memoryTypeIndex = types ? __builtin_ctz(types) : 0,
	};
	VkDeviceMemory imported;
	ok(AllocateMemory(dev, &alloc, NULL, &imported), "importing the dma-buf");
	ok(BindImageMemory(dev, image, imported, 0), "binding the import");

	VkBufferCreateInfo buffer_info = {
		.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO,
		.size = (VkDeviceSize)width * height * bytes,
		.usage = VK_BUFFER_USAGE_TRANSFER_DST_BIT,
	};
	VkBuffer buffer;
	ok(CreateBuffer(dev, &buffer_info, NULL, &buffer), "buffer");
	GetBufferMemoryRequirements(dev, buffer, &need);
	VkMemoryAllocateInfo host = {
		.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO,
		.allocationSize = need.size,
		.memoryTypeIndex = host_memory,
	};
	VkDeviceMemory memory;
	void *at;
	ok(AllocateMemory(dev, &host, NULL, &memory), "host memory");
	ok(BindBufferMemory(dev, buffer, memory, 0), "binding the buffer");
	ok(MapMemory(dev, memory, 0, VK_WHOLE_SIZE, 0, &at), "mapping");

	VkCommandBufferBeginInfo begin = {
		.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO,
		.flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT,
	};
	ok(BeginCommandBuffer(cmd, &begin), "begin");
	VkImageMemoryBarrier acquire = {
		.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
		.dstAccessMask = VK_ACCESS_TRANSFER_READ_BIT,
		.oldLayout = VK_IMAGE_LAYOUT_GENERAL,
		.newLayout = VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
		.srcQueueFamilyIndex = VK_QUEUE_FAMILY_EXTERNAL,
		.dstQueueFamilyIndex = family,
		.image = image,
		.subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1},
	};
	CmdPipelineBarrier(cmd, VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT,
			   0, 0, NULL, 0, NULL, 1, &acquire);
	VkBufferImageCopy region = {
		.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1},
		.imageExtent = {width, height, 1},
	};
	CmdCopyImageToBuffer(cmd, image, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL, buffer, 1, &region);
	VkMemoryBarrier to_host = {
		.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER,
		.srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT,
		.dstAccessMask = VK_ACCESS_HOST_READ_BIT,
	};
	CmdPipelineBarrier(cmd, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_HOST_BIT, 0, 1,
			   &to_host, 0, NULL, 0, NULL);
	ok(EndCommandBuffer(cmd), "end");
	VkSubmitInfo submit = {
		.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO,
		.commandBufferCount = 1,
		.pCommandBuffers = &cmd,
	};
	ok(QueueSubmit(queue, 1, &submit, fence), "submit");
	ok(WaitForFences(dev, 1, &fence, VK_TRUE, UINT64_MAX), "wait");
	ok(ResetFences(dev, 1, &fence), "reset");
	memcpy(out, at, buffer_info.size);
	DestroyBuffer(dev, buffer, NULL);
	FreeMemory(dev, memory, NULL);
	DestroyImage(dev, image, NULL);
	FreeMemory(dev, imported, NULL);
}

static void md5_of(const AVFrame *f, uint8_t *const data[4], const int lines[4], char hex[33])
{
	int size = av_image_get_buffer_size(AV_PIX_FMT_NV12, f->width, f->height, 1);
	uint8_t *packed = av_malloc(size), sum[16];
	av_image_copy_to_buffer(packed, size, (const uint8_t *const *)data, lines, AV_PIX_FMT_NV12,
				f->width, f->height, 1);
	av_md5_sum(sum, packed, size);
	av_free(packed);
	for (int k = 0; k < 16; k++)
		sprintf(hex + 2 * k, "%02x", sum[k]);
}

static int judge(AVFrame *frame, int n)
{
	AVHWFramesContext *frames = (AVHWFramesContext *)frame->hw_frames_ctx->data;
	AVFrame *down = av_frame_alloc(), *drm = av_frame_alloc();
	int r = av_hwframe_transfer_data(down, frame, 0);
	if (r < 0)
		die("downloading a frame", r);
	drm->format = AV_PIX_FMT_DRM_PRIME;
	if ((r = av_hwframe_map(drm, frame, AV_HWFRAME_MAP_READ)) < 0)
		die("mapping a frame to drm prime", r);
	const AVDRMFrameDescriptor *d = (const AVDRMFrameDescriptor *)drm->data[0];
	const uint32_t fourcc[2] = {DRM_FORMAT_R8, DRM_FORMAT_GR88};
	if (d->nb_layers != 2)
		die("layers", d->nb_layers);
	for (int k = 0; k < 2; k++)
		if (d->layers[k].format != fourcc[k] || d->layers[k].nb_planes != 1)
			die("a layer not as nv12's", k);
	/* The map may leave its wait in the dma-buf's fences, which an import
	 * through vulkan does not see, so the frame is waited for here. */
	AVVkFrame *f = (AVVkFrame *)frame->data[0];
	AVVulkanFramesContext *hw = frames->hwctx;
	hw->lock_frame(frames, f);
	VkSemaphoreWaitInfo wait = {
		.sType = VK_STRUCTURE_TYPE_SEMAPHORE_WAIT_INFO,
		.semaphoreCount = 1,
		.pSemaphores = f->sem,
		.pValues = f->sem_value,
	};
	VkResult waited = WaitSemaphores(vk->act_dev, &wait, UINT64_MAX);
	hw->unlock_frame(frames, f);
	ok(waited, "waiting for the frame");

	uint32_t w = frames->width, h = frames->height;
	uint8_t *planes[4] = {av_malloc(w * h), av_malloc(w * h / 2)};
	int lines[4] = {w, w};
	const VkFormat format[2] = {VK_FORMAT_R8_UNORM, VK_FORMAT_R8G8_UNORM};
	for (int k = 0; k < 2; k++) {
		const AVDRMPlaneDescriptor *p = &d->layers[k].planes[0];
		const AVDRMObjectDescriptor *o = &d->objects[p->object_index];
		if (n == 0 && k == 0)
			fprintf(stderr, "modifier %#llx\n", (unsigned long long)o->format_modifier);
		read_layer(o->fd, o->format_modifier, format[k], w >> k, h >> k, k + 1, p->offset,
			   p->pitch, planes[k]);
	}
	char read[33], downloaded[33];
	md5_of(frame, planes, lines, read);
	md5_of(down, down->data, down->linesize, downloaded);
	printf("%s\n", read);
	int same = !strcmp(read, downloaded);
	if (!same)
		fprintf(stderr, "frame %d: the imports read %s, the download %s\n", n, read,
			downloaded);
	av_free(planes[0]);
	av_free(planes[1]);
	av_frame_free(&drm);
	av_frame_free(&down);
	return same;
}

int main(int argc, char **argv)
{
	if (argc != 2) {
		fprintf(stderr, "usage: dmabuf-decode <stream>\n");
		return 2;
	}
	AVFormatContext *in = NULL;
	const AVCodec *codec;
	int r;
	if ((r = avformat_open_input(&in, argv[1], NULL, NULL)) < 0 ||
	    (r = avformat_find_stream_info(in, NULL)) < 0)
		die("opening the stream", r);
	int stream = av_find_best_stream(in, AVMEDIA_TYPE_VIDEO, -1, -1, &codec, 0);
	if (stream < 0)
		die("no video", stream);
	AVCodecContext *avctx = avcodec_alloc_context3(codec);
	avcodec_parameters_to_context(avctx, in->streams[stream]->codecpar);
	if ((r = av_hwdevice_ctx_create(&avctx->hw_device_ctx, AV_HWDEVICE_TYPE_VULKAN, NULL, NULL,
					0)) < 0)
		die("a vulkan device", r);
	open_vulkan(avctx->hw_device_ctx);
	list_modifiers();
	avctx->get_format = get_format;
	if ((r = avcodec_open2(avctx, codec, NULL)) < 0)
		die("opening the decoder", r);

	AVPacket *packet = av_packet_alloc();
	AVFrame *frame = av_frame_alloc();
	int frames = 0, wrong = 0, more = 1;
	while (more) {
		more = av_read_frame(in, packet) >= 0;
		if (more && packet->stream_index != stream) {
			av_packet_unref(packet);
			continue;
		}
		if ((r = avcodec_send_packet(avctx, more ? packet : NULL)) < 0)
			die("decoding", r);
		av_packet_unref(packet);
		while ((r = avcodec_receive_frame(avctx, frame)) >= 0) {
			if (frame->format != AV_PIX_FMT_VULKAN)
				die("a frame not decoded on the device", frame->format);
			wrong += !judge(frame, frames++);
			av_frame_unref(frame);
		}
		if (r != AVERROR(EAGAIN) && r != AVERROR_EOF)
			die("decoding", r);
	}
	fprintf(stderr, "%d frames, %d read otherwise through the imports\n", frames, wrong);
	return wrong != 0;
}
