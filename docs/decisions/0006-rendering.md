# ADR-0006 — Renderer
Estado: PROPOSED. GLES/EGL inicial con Smithay, GLSL y motor de materiales propio. Vulkan/otros backends solo tras medir. Gaussian como referencia y Dual Kawase como candidato optimizado. Separar composición within-window y behind-window. Verificar precisión, perfiles de color, GPU, caché y fallback en SupraLab antes de integrar.


### EGL candidate API integration (IMPLEMENTED, CI pending)
Two independent jobs: exact integer GLES3 shader/CPU reference on nonuniform overlapping ARGB/XRGB scenes, and real dynamic Wayland right-edge resize rendered through the GLES candidate from retained raw snapshots, compared byte-for-byte with CPU and independent host capture. Actual GL fence waited before readback. Explicit Mesa llvmpipe software execution, fresh private subprocess per frame, no physical GPU, Smithay renderer integration, zero-copy DMA-BUF, benchmark or production adoption. Existing CPU gates retain their original path. ADR-0006 remains PROPOSED.
