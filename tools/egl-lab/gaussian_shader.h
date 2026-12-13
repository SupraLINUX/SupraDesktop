/* Shared original separable Gaussian fragment shader, laboratory only. */
static const char *gaussian_fs="#version 300 es\nprecision highp float;precision highp int;precision highp sampler2D;"
    "uniform sampler2D source;uniform int radius;uniform ivec2 direction;uniform float weights[73];"
    "layout(location=0) out vec4 pixel;"
    "void main(){ivec2 p=ivec2(gl_FragCoord.xy);vec3 value=vec3(0.0);"
    "for(int i=-36;i<=36;i++){if(i < -radius || i > radius)continue;"
    "ivec2 q=clamp(p+i*direction,ivec2(0),textureSize(source,0)-ivec2(1));"
    "value+=texelFetch(source,q,0).rgb*weights[i+radius];}"
    "pixel=vec4(clamp(value,0.0,1.0),1.0);}";
