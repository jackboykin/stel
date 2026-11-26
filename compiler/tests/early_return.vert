#version 450
void main() {
  gl_Position = vec4(0.0, 0.0, 0.0, 1.0);
  if ((gl_VertexIndex & 1) != 0) return;
  gl_Position = vec4(float(gl_VertexIndex), 0.5, 0.0, 1.0);
}
