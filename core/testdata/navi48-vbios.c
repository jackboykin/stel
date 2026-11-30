/* Writes the tables of a navi 48's vbios that the core reads to stdout, laid
 * out by linux's own atomfirmware.h. The gate checks the output matches
 * navi48-vbios.bin:
 *
 *   cc -I <linux>/drivers/gpu/drm/amd/include core/testdata/navi48-vbios.c
 *
 * The values are an RX 9070 XT's (XFX, 113-48XC6SHD1-P02). Its rom header
 * calls itself revision 2.3 and four bytes longer than the 2.2 the header
 * lays out; those four are left zero here.
 */
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#define __counted_by(n)
#include "atomfirmware.h"

#define SIGNATURE " 761295520"
#define SIGNATURE_AT 0x30
#define CHECKSUM_AT 0x21

struct records {
	struct atom_i2c_record i2c;
	struct atom_hpd_int_record hpd;
	struct atom_connector_caps_record caps;
	struct atom_connector_speed_record speed;
	struct atom_bracket_layout_record_v2 bracket;
	struct atom_common_record_header end;
	uint8_t pad[2];
};

/* connector object, encoder object, device tag, i2c id, hpd pin, the most
 * the connector carries in MHz, then where it sits on the bracket. */
static const uint16_t paths[][10] = {
	{0x3113, 0x211e, 0x0008, 0x92, 1, 13500, 0x12, 0x09, 1},
	{0x3213, 0x221e, 0x0080, 0x91, 2, 13500, 0x12, 0x09, 2},
	{0x3313, 0x2120, 0x0200, 0x90, 3, 13500, 0x12, 0x09, 3},
	{0x340c, 0x2220, 0x0400, 0x93, 4, 12000, 0x0f, 0x07, 4},
};
#define PATHS (sizeof paths / sizeof paths[0])

/* A pin's data register as a dword index into the register bar, its bit
 * there, its mask's bit, and its id. */
static const struct atom_gpio_pin_assignment pins[] = {
	{0x5db5, 0, 0, 0x01},	{0x5db5, 8, 8, 0x02},	{0x5db5, 16, 16, 0x03},
	{0x5db5, 24, 20, 0x04}, {0x5db5, 26, 24, 0x05}, {0x5d91, 8, 8, 0x90},
	{0x5d95, 8, 8, 0x91},	{0x5d99, 8, 8, 0x92},	{0x5d9d, 8, 8, 0x93},
	{0x5da9, 8, 8, 0x97},	{0x5d89, 0, 0, 0x08},	{0x5d89, 8, 4, 0x09},
	{0x5d89, 16, 8, 0x0a},	{0x5d89, 20, 12, 0x0b}, {0x5d89, 21, 16, 0x0c},
	{0x5d89, 22, 20, 0x0d}, {0x5db1, 0, 0, 0x10},	{0x5db1, 8, 8, 0x11},
	{0x5db1, 16, 16, 0x13}, {0x5db1, 24, 24, 0x14},
};

static uint8_t bin[1 << 10];

int main(void)
{
	size_t at = 0x50;

	bin[0] = 0x55;
	bin[1] = 0xaa;
	bin[OFFSET_TO_ATOM_ROM_IMAGE_SIZE] = sizeof bin >> 9;
	memcpy(bin + SIGNATURE_AT, SIGNATURE, strlen(SIGNATURE));
	memcpy(bin + OFFSET_TO_ATOM_ROM_HEADER_POINTER, &(uint16_t){at}, 2);

	struct atom_rom_header_v2_2 *rom = (void *)(bin + at);
	at += sizeof *rom + 4;
	*rom = (struct atom_rom_header_v2_2){
		.table_header = {sizeof *rom + 4, 2, 3},
		.atom_bios_string = "ATOM",
		.masterdatatable_offset = at,
	};

	struct atom_master_data_table_v2_1 *master = (void *)(bin + at);
	at += sizeof *master;
	master->table_header = (struct atom_common_table_header){sizeof *master, 2, 1};

	struct atom_gpio_pin_lut_v2_1 *lut = (void *)(bin + at);
	master->listOfdatatables.gpio_pin_lut = at;
	lut->table_header = (struct atom_common_table_header){sizeof *lut + sizeof pins, 2, 1};
	memcpy(lut->gpio_pin, pins, sizeof pins);
	at += sizeof *lut + sizeof pins;

	struct display_object_info_table_v1_5 *obj = (void *)(bin + at);
	size_t records = sizeof *obj + PATHS * sizeof obj->display_path[0];
	master->listOfdatatables.displayobjectinfo = at;
	*obj = (struct display_object_info_table_v1_5){
		.table_header = {records + PATHS * sizeof(struct records), 1, 5},
		.supporteddevices = 0x0688,
		.number_of_path = PATHS,
	};
	for (size_t i = 0; i < PATHS; i++) {
		const uint16_t *p = paths[i];
		size_t rec = records + i * sizeof(struct records);
		obj->display_path[i] = (struct atom_display_object_path_v3){
			.display_objid = p[0],
			.disp_recordoffset = rec,
			.encoderobjid = p[1],
			.device_tag = p[2],
		};
		*(struct records *)((uint8_t *)obj + rec) = (struct records){
			.i2c = {{ATOM_I2C_RECORD_TYPE, sizeof(struct atom_i2c_record)}, p[3]},
			.hpd = {{ATOM_HPD_INT_RECORD_TYPE, sizeof(struct atom_hpd_int_record)},
				p[4]},
			.caps = {{ATOM_CONNECTOR_CAP_RECORD_TYPE,
				  sizeof(struct atom_connector_caps_record)}},
			.speed = {{ATOM_CONNECTOR_SPEED_UPTO,
				   sizeof(struct atom_connector_speed_record)},
				  p[5]},
			.bracket = {{ATOM_BRACKET_LAYOUT_V2_RECORD_TYPE,
				     sizeof(struct atom_bracket_layout_record_v2)},
				    p[6],
				    p[7],
				    p[8]},
			.end = {ATOM_RECORD_END_TYPE},
		};
	}
	at += obj->table_header.structuresize;
	if (at > sizeof bin)
		return 1;

	uint8_t sum = 0;
	for (size_t i = 0; i < sizeof bin; i++)
		sum += bin[i];
	bin[CHECKSUM_AT] = -sum;
	return fwrite(bin, 1, sizeof bin, stdout) != sizeof bin;
}
