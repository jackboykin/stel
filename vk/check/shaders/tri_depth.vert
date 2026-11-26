#version 450
layout(push_constant) uniform PC {
    vec4 color;
    float z0;
    float z1;
    float z2;
    float flip;
} pc;
layout(location = 0) out vec4 v_color;
void main() {
    vec2 pos[3] = vec2[3](
        vec2(-0.8, -0.7),
        vec2(0.8, -0.2),
        vec2(-0.2, 0.8)
    );
    vec2 p = pos[gl_VertexIndex];
    if (pc.flip > 0.5) {
        p = vec2(-p.x, p.y);
    }
    float z = (gl_VertexIndex == 0) ? pc.z0 : ((gl_VertexIndex == 1) ? pc.z1 : pc.z2);
    gl_Position = vec4(p, z, 1.0);
    v_color = pc.color;
}
