#!/bin/sh
# Generate every llama.cpp Vulkan shader variant into spir-v, as its build
# does (vulkan-shaders-gen driving glslc), with every glslc feature but
# coopmat2 (NV only; radv does not expose it). The shaders the differential
# pass runs are the ones with a case file beside this script.
# llama.cpp is the one pin.toml names.
set -eu
V=${STEL_LLAMA:?run inside nix develop}/ggml/src/ggml-vulkan/vulkan-shaders
G=$(command -v glslc)
here=$(dirname "$(realpath "$0")")
O=$here/../../target/diff/corpus/llama
mkdir -p $O/spv $O/run
cd $O
# The generator also writes a C++ table of each shader, which nothing here reads.
hpp=$(mktemp -d)
trap 'rm -rf "$hpp"' EXIT
[ -x gen ] || nice c++ -O1 -std=c++17 -pthread \
  -DGGML_VULKAN_COOPMAT_GLSLC_SUPPORT -DGGML_VULKAN_COOPMAT_MAINTENANCE1_GLSLC_SUPPORT \
  -DGGML_VULKAN_INTEGER_DOT_GLSLC_SUPPORT -DGGML_VULKAN_BFLOAT16_GLSLC_SUPPORT \
  -DGGML_VULKAN_FLOAT_E2M1_GLSLC_SUPPORT -DGGML_VULKAN_FLOAT_E4M3_GLSLC_SUPPORT \
  $V/vulkan-shaders-gen.cpp -o gen
# The shaders are made once; the cases are laid out again each time, so one
# added or changed here is the one that runs.
[ -e spv/.made ] || {
  for f in $V/*.comp; do
    b=$(basename $f .comp)
    nice ./gen --glslc $G --source $f --output-dir spv --target-hpp $hpp/$b.hpp \
      --target-cpp $hpp/$b.cpp > /dev/null 2>&1 || echo "FAIL $b"
  done
  : > spv/.made
}
rm -rf run
mkdir run
for c in "$here"/*.case; do
  cp "$c" spv/"$(basename "$c" .case)".spv run/
done
