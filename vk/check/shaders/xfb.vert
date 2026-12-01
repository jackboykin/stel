#version 450
// Each vertex's outputs are its index, as exact floats: the position to
// buffer 0, a colour to buffer 1 past a gap of 16 bytes left unwritten.
layout(xfb_buffer = 0, xfb_stride = 16) out gl_PerVertex {
    layout(xfb_offset = 0) vec4 gl_Position;
};
layout(location = 0, xfb_buffer = 1, xfb_stride = 32, xfb_offset = 16) out vec4 v_color;
void main() {
    float i = float(gl_VertexIndex);
    gl_Position = vec4(i, -i, 0.5, 1.0);
    v_color = vec4(i + 0.5, 2.0 * i, 0.25 * i, 7.0);
}
