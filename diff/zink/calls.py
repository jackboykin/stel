"""What a captured session asked of its Vulkan driver.

Reads gfxrecon-convert's jsonl on stdin and prints: every command with its
call count, the instance and device extensions enabled, the features
enabled at device creation (every true member of the pNext chain), image
creations by format, tiling, usage and external handle, descriptor types in
set layouts, dynamic states and stage counts in pipelines and shader
objects, and the memory types allocated from.

  gfxrecon-convert --format jsonl --output stdout x.gfxr | python3 -I calls.py
"""

import json
import sys
from collections import Counter

calls = Counter()
images = Counter()
descs = Counter()
dyn = Counter()
stages = Counter()
mem = Counter()
exts = {}
features = set()


def true_members(s, prefix):
    if not isinstance(s, dict):
        return
    for k, v in s.items():
        if k == "pNext":
            true_members(v, "")
        elif v == 1 and k not in ("sType",) and isinstance(v, int):
            features.add((s.get("sType", prefix), k))
        elif isinstance(v, dict) and k == "pEnabledFeatures":
            true_members(v, "VkPhysicalDeviceFeatures")


def chain(s):
    while isinstance(s, dict):
        yield s
        s = s.get("pNext")


def each(v):
    return v if isinstance(v, list) else [v]


for line in sys.stdin:
    o = json.loads(line)
    f = o.get("function")
    if not f:
        continue
    name = f["name"]
    calls[name] += 1
    a = f.get("args", {})
    ci = a.get("pCreateInfo") or a.get("pCreateInfos") or a.get("pAllocateInfo")
    if name == "vkCreateInstance":
        exts[f"instance {calls[name]}"] = ci["ppEnabledExtensionNames"] or []
    elif name == "vkCreateDevice":
        exts[f"device {calls[name]}"] = ci["ppEnabledExtensionNames"] or []
        true_members(ci.get("pNext"), "")
        true_members(ci.get("pEnabledFeatures"), "VkPhysicalDeviceFeatures")
    elif name == "vkCreateImage":
        ext = [c.get("handleTypes") for c in chain(ci) if "handleTypes" in c]
        mod = [c["sType"][20:] for c in chain(ci) if "MODIFIER" in c.get("sType", "")]
        images[
            (
                ci["format"],
                ci["tiling"],
                ci["usage"],
                ci["samples"],
                ci["imageType"],
                str(ext),
                str(mod),
            )
        ] += 1
    elif name == "vkCreateDescriptorSetLayout":
        for b in each(ci.get("pBindings") or []):
            descs[b["descriptorType"]] += b["descriptorCount"]
    elif name in ("vkCreateGraphicsPipelines", "vkCreateComputePipelines"):
        for p in each(ci):
            for s in each(p.get("pStages") or []):
                stages[(name[8:], s["stage"])] += 1
            ds = p.get("pDynamicState")
            for d in each(ds["pDynamicStates"] if ds else []):
                dyn[d] += 1
            for c in chain(p):
                if "GRAPHICS_PIPELINE_LIBRARY" in c.get("sType", ""):
                    stages[("library", c.get("flags"))] += 1
    elif name == "vkCreateShadersEXT":
        for s in each(ci):
            stages[("shader object", s["stage"])] += 1
    elif name == "vkAllocateMemory":
        mem[ci["memoryTypeIndex"]] += 1


def show(title, c):
    print(f"## {title}")
    for k, n in sorted(c.items(), key=lambda kv: (-kv[1], str(kv[0]))):
        print(f"{n:8} {k}")
    print()


show("commands", calls)
for k, v in exts.items():
    print(f"## {k} extensions ({len(v)})")
    print(" ".join(sorted(v)))
    print()
print(f"## features enabled ({len(features)})")
for s, k in sorted(features):
    print(f"  {s} {k}")
print()
show("images (format, tiling, usage, samples, type, external, modifier)", images)
show("descriptor types in set layouts", descs)
show("pipeline stages", stages)
show("dynamic states", dyn)
show("memory type of allocations", mem)
