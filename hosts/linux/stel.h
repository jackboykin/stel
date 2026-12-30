/* SPDX-License-Identifier: MIT */
/*
 * The seam between the kernel host's two halves. glue.c holds the kernel
 * objects (the pci driver, the drm device, gem objects, the interrupt and the
 * display); host.rs holds the card. Functions named stel_card_*, stel_open_*
 * and stel_blocks_* are Rust's; stel_glue_* are C's, for Rust to call.
 *
 * A Rust entry may sleep, but for those said here to be callable from any
 * context: stel_card_irq (only from the interrupt handler, never
 * concurrently with itself), stel_card_gen, stel_card_faulting and the
 * scan's.
 */
#ifndef STEL_H
#define STEL_H

#include <linux/types.h>

struct pci_dev;
struct drm_device;
struct drm_file;
struct stel_card;
struct stel_open;
struct stel_queue;

struct stel_bars {
	void __iomem *regs;
	u64 regs_len;
	void __iomem *doorbells;
	u64 doorbells_len;
	u64 doorbells_bus;
	void __iomem *vram;
	u64 vram_len;
	u64 vram_bus;
};

struct stel_surface {
	u64 vram_offset;
	u32 pitch_bytes;
	u32 format;
};

/*
 * A display: a timing, as drm_display_mode has one, and the surface its pipe
 * scans, of the timing's active size.
 */
struct stel_mode {
	struct stel_surface surface;
	u32 clock_khz;
	u32 hdisplay;
	u32 hsync_start;
	u32 hsync_end;
	u32 htotal;
	u32 vdisplay;
	u32 vsync_start;
	u32 vsync_end;
	u32 vtotal;
	bool hsync_low;
	bool vsync_low;
};

/*
 * What stel_card_irq heard: an interrupt a fence waiter may be waiting on,
 * the lit pipe taking the surface it was last flipped to, a fault, which is a
 * client's unless stel_card_faulting, the lit display's scan reaching the
 * vertical blank's vstartup line, the video ring's trap, after which the ring
 * may be handed its next job, and a sink coming to a connector or going from
 * one.
 */
#define STEL_IRQ_FENCE (1u << 0)
#define STEL_IRQ_FLIP (1u << 1)
#define STEL_IRQ_FAULT (1u << 2)
#define STEL_IRQ_BLANK (1u << 3)
#define STEL_IRQ_VIDEO (1u << 4)
#define STEL_IRQ_PLUG (1u << 5)
#define STEL_IRQ_PULSE (1u << 6)

struct stel_bus_run {
	u64 bus_addr;
	u32 pages;
	u32 pad;
};

struct stel_card *stel_card_bring_up(struct pci_dev *pdev, struct drm_device *drm,
				     const struct stel_bars *bars);
/*
 * Leave the card as power-on does; later calls fail, until stel_card_free.
 * False if the reset failed, and the card may still reach host memory.
 */
bool stel_card_shut_down(struct stel_card *card);
/*
 * Leave the card running and lit for the next build of stel to take over;
 * one that cannot be handed off is shut down instead. Later calls fail, until
 * stel_card_free. False if the card may still reach host memory.
 */
bool stel_card_hand_off(struct stel_card *card);
/*
 * For a machine going down: stop the display and take the card off the bus,
 * with no reset. Later calls fail.
 */
void stel_card_halt(struct stel_card *card);
void stel_card_free(struct stel_card *card);
u32 stel_card_irq(struct stel_card *card);
u64 stel_card_gen(struct stel_card *card);
bool stel_card_faulting(struct stel_card *card);
/* Say that the card itself faulted, so that a reset is due. */
void stel_card_fault(struct stel_card *card);
/*
 * Mode1 recovery in two halves so glue.c can zap CPU mappings between them:
 * the first refuses every call and returns the generation it ends, or 0
 * where no reset was needed; the second shuts the card down, sets *reset_ok
 * if the reset went through, and brings it up again.
 */
u64 stel_card_begin_reset(struct stel_card *card);
int stel_card_finish_reset(struct stel_card *card, bool *reset_ok);
/* Between the two: keep the open's queues as the reset finds them. */
void stel_open_note_end(struct stel_card *card, struct stel_open *open);

/* For debugfs, into the seq_file m. */
void stel_card_show(struct stel_card *card, void *m);
void stel_open_show(struct stel_card *card, struct stel_open *open, void *m);
void stel_card_show_last_end(struct stel_card *card, void *m);

struct stel_sensed {
	s64 socket_uw;
	s64 energy_uj;
	s64 gfx_hz;
	s64 memory_hz;
	s64 edge_mc;
	s64 hotspot_mc;
	s64 memory_mc;
	s64 fan_rpm;
	s64 gfx_mv;
	s64 gfx_busy_percent;
	s64 vram_total;
	s64 vram_used;
};
int stel_card_sense(struct stel_card *card, struct stel_sensed *out);
bool stel_card_counts_energy(struct stel_card *card);
extern const u32 stel_energy_tick_s;

/* Whether the display's connector senses a sink: 1 or 0, or -errno. */
int stel_card_plugged(struct stel_card *card);
/* The edid of the display's monitor, as many whole blocks as fit: its length, or -errno. */
int stel_card_edid(struct stel_card *card, u8 *buf, size_t len);
/* 0 if the display can be lit at mode's timing, else -errno; mode's surface is unread. */
int stel_card_takes(struct stel_card *card, const struct stel_mode *mode);
/*
 * Walk the display to mode's timing, showing its surface, or off when mode
 * is NULL: not while stel_card_irq runs.
 */
int stel_card_settle(struct stel_card *card, const struct stel_mode *mode);
/*
 * The lit display's scan, from any context; each fails with -ENODEV, or
 * counts nothing, once the card has reset, which leaves nothing lit.
 *
 * Have each vertical blank raise an interrupt, or none: not while
 * stel_card_irq runs.
 */
int stel_card_watch_blanks(struct stel_card *card, bool on);
u32 stel_card_blanks(struct stel_card *card);
/*
 * Where the scan is, counted from the frame's first active pixel: a line
 * below the mode's vdisplay is being shown, one from there to its vtotal
 * is of the vertical blank.
 */
int stel_card_position(struct stel_card *card, u32 *line, u32 *pixel);
/* Have the timing generator sum each frame it sends, or stop: one caller at a time. */
int stel_card_watch_crc(struct stel_card *card, bool on);
int stel_card_crc(struct stel_card *card, u32 sums[3]);
/* The lit pipe shows the surface from its next vertical blank. */
int stel_card_flip(struct stel_card *card, const struct stel_surface *surface);
int stel_card_flush_hdp(struct stel_card *card);
/*
 * The lit pipe draws the cursor at vram_offset from its next vertical blank,
 * its top left corner at x, y on the mode, or none unless shown: a square of
 * stel_cursor_side premultiplied argb pixels, in rows as wide, on a page.
 */
int stel_card_cursor(struct stel_card *card, bool shown, u64 vram_offset, s32 x, s32 y);

struct stel_open *stel_open_new(struct stel_card *card);
/* Destroys the open's queues, so closing its handles suspends nothing. */
void stel_open_quiesce(struct stel_card *card, struct stel_open *open, struct drm_file *file);
void stel_open_free(struct stel_card *card, struct stel_open *open, struct drm_file *file);
/*
 * Tell the open's queues elapsed_ms passed since they were last watched:
 * whether any still has work outstanding. A queue whose fence stands still
 * with work behind it too long is taken off the card and destroyed, as its
 * file destroying it would, and so are all of an open that faulted. A card
 * that does not give one up has ended, which schedules its reset.
 */
bool stel_open_watch(struct stel_card *card, struct stel_open *open, struct drm_file *file,
		     u32 elapsed_ms);
/*
 * Tell the card's own ring, the video ring, elapsed_ms passed since it was
 * last watched: whether it still has work. A free ring is handed its next
 * job; one whose job hangs ends the card, as a queue's does.
 */
bool stel_card_watch(struct stel_card *card, u32 elapsed_ms);
/*
 * Hand the video ring its next job if it is free, as after its trap. The queue
 * whose job is done has its fence word written.
 */
void stel_card_pump(struct stel_card *card);

extern const u64 stel_block_bytes;
extern const u64 stel_va_window_bytes;
extern const u32 stel_blanks;
extern const u32 stel_formats[];
extern const u32 stel_format_count;
extern const u32 stel_cursor_side;

int stel_blocks_alloc(struct stel_card *card, u32 *blocks, u32 count, bool contiguous,
		      u64 *gen_out);
void stel_blocks_free(struct stel_card *card, const u32 *blocks, u32 count, u64 gen);
int stel_open_map(struct stel_card *card, struct stel_open *open, const u32 *blocks, u32 count,
		  u64 bo_gen, bool uncached, u64 *va);
int stel_open_map_bus(struct stel_card *card, struct stel_open *open,
		      const struct stel_bus_run *runs, u32 run_count, bool writable, bool uncached,
		      u64 *va, u64 *stuck);
/*
 * Take count blocks from va out of the open's space: 0, or the generation
 * whose reset must finish before the card no longer reaches them.
 */
u64 stel_open_unmap(struct stel_card *card, struct stel_open *open, u64 va, u32 count);

struct stel_card *stel_glue_card(struct drm_device *dev);
struct stel_open *stel_glue_open(struct drm_file *file);
u64 stel_glue_host_bytes(struct drm_device *dev);
void stel_glue_schedule_reset(struct drm_device *dev);
/* A turn was given up: wake its first waiter. */
void stel_glue_changed(struct drm_device *dev, unsigned long key);
/* How many times so far. */
u64 stel_glue_changes(struct drm_device *dev);
/* Sleep until that is no longer seen. */
void stel_glue_rest(struct drm_device *dev, unsigned long key, u64 seen);
/* Watch every open's queues soon, and on until none has work outstanding. */
void stel_glue_watch(struct drm_device *dev);
int stel_glue_bo_create(struct drm_file *file, u64 bytes, bool host, bool contiguous, bool uncached,
			u32 *handle);
int stel_glue_bo_lookup(struct drm_file *file, u32 handle, u64 *va, u64 *map_offset, u64 *bytes,
			bool *host, bool *writable);
struct stel_queue_page {
	struct stel_queue *queue;
	u64 *word;
	u64 bus_addr;
	u64 map_offset;
};
/*
 * The page of a queue about to be made on the card of generation gen, which
 * file may map to read. It outlives every write of the card's: released, it
 * is freed once the card is off it, or else once gen's reset is done.
 */
int stel_glue_queue_create(struct drm_file *file, u64 gen, struct stel_queue_page *out);
void stel_glue_queue_release(struct drm_file *file, struct stel_queue *q, bool off);
void stel_glue_queue_get(struct stel_queue *q);
void stel_glue_queue_put(struct stel_queue *q);
/*
 * 1 if the queue's fence word reached value, 0 on timeout,
 * -ENODEV once unplugged, -EIO on fault/reset, -ETIMEDOUT if the queue hung,
 * -EINVAL if it was destroyed.
 */
long stel_glue_wait(struct drm_device *dev, struct stel_queue *q, u64 value, u64 timeout_ns);
/*
 * A new sync file fd whose fence signals once the fence word of its queue
 * reaches value, or with -ENODEV, -EIO, -ETIMEDOUT or -ECANCELED as
 * stel_glue_wait would end; or a negative errno. The caller holds the
 * queue for the call.
 */
int stel_glue_sync_file(struct drm_device *dev, struct stel_queue *q, u64 value);

#endif
