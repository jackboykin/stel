#!/bin/sh
# Emit a Vulkan ICD manifest pointing at the library given, at the ceiling
# version the loader negotiates down from (`vk/src/advert.rs`).
set -eu
lib=${1:?usage: icd-json.sh <library_path>}
cat << JSON
{
    "file_format_version": "1.0.0",
    "ICD": {
        "library_path": "$lib",
        "api_version": "1.4.0"
    }
}
JSON
