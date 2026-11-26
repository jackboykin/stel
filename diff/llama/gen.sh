#!/bin/sh
# Generate every llama.cpp Vulkan shader variant into spir-v, as its build
# does (vulkan-shaders-gen driving glslc), with every glslc feature but
# coopmat2 (NV only; radv does not expose it).
# llama.cpp is pinned at 9c003a97ab34a69cc49243f9b02014038205ffae in
# ~/.cache/stel/ref/llama.cpp (sparse: ggml/src/ggml-vulkan).
set -eu
V=$HOME/.cache/stel/ref/llama.cpp/ggml/src/ggml-vulkan/vulkan-shaders
G=$(command -v glslc)
O=$HOME/.cache/stel/diff/llama
mkdir -p $O/spv $O/hpp
cd $O
[ -x gen ] || nice c++ -O1 -std=c++17 -pthread \
  -DGGML_VULKAN_COOPMAT_GLSLC_SUPPORT -DGGML_VULKAN_COOPMAT_MAINTENANCE1_GLSLC_SUPPORT \
  -DGGML_VULKAN_INTEGER_DOT_GLSLC_SUPPORT -DGGML_VULKAN_BFLOAT16_GLSLC_SUPPORT \
  -DGGML_VULKAN_FLOAT_E2M1_GLSLC_SUPPORT -DGGML_VULKAN_FLOAT_E4M3_GLSLC_SUPPORT \
  $V/vulkan-shaders-gen.cpp -o gen
for f in $V/*.comp; do
  b=$(basename $f .comp)
  nice ./gen --glslc $G --source $f --output-dir spv --target-hpp hpp/$b.hpp \
    --target-cpp hpp/$b.cpp > hpp/$b.log 2>&1 || echo "FAIL $b"
done
