#version 450
layout(location = 0) out vec4 out_color;
// A discard written as a call of a function that only kills, as zink
// writes one, in a branch the fragment goes on from.
void kill() { discard; }
void main() {
    // A checkerboard of 4x4 tiles: where bit 2 of x and of y differ, the
    // fragment is discarded.
    if (((uint(gl_FragCoord.x) ^ uint(gl_FragCoord.y)) & 4u) != 0u) {
        kill();
    }
    out_color = vec4(gl_FragCoord.xy / 64.0, 0.75, 1.0);
}
