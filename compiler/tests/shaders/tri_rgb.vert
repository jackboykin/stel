#version 450
layout(location = 0) out vec3 v_color;
void main() {
    vec2 pos[3] = vec2[3](
        vec2(0.0, -0.8),
        vec2(0.8, 0.7),
        vec2(-0.8, 0.7)
    );
    vec3 col[3] = vec3[3](
        vec3(1.0, 0.0, 0.0),
        vec3(0.0, 1.0, 0.0),
        vec3(0.0, 0.0, 1.0)
    );
    gl_Position = vec4(pos[gl_VertexIndex], 0.5, 1.0);
    v_color = col[gl_VertexIndex];
}
