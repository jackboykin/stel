#!/bin/sh
# Disassemble a raw gfx12 code dump, as `stel-diff ... --dump` writes them: dis.sh <code.bin>
# llvm comes from the dev shell.
t=/tmp/dis.$$
python3 -I -c "import sys,struct; d=open(sys.argv[1],'rb').read(); print('.text'); [print('.long 0x%08x' % w) for (w,) in struct.iter_unpack('<I', d)]" "$1" > $t.s
clang -target amdgcn-amd-amdhsa -mcpu=gfx1201 -c $t.s -o $t.o && llvm-objdump -d --mcpu=gfx1201 $t.o | grep -P '^\t' | sed -E 's|^\s+||; s|\s*//.*$||'
rm -f $t.s $t.o
