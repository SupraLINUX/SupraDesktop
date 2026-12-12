# Materiales — registro de hipótesis visuales

**AVISO DE PROCEDENCIA — NO OPERATIVO:** las cifras históricas de este borrador no están verificadas independientemente y no constituyen parámetros de producción aprobados. No utilizar recursos de diseño de Apple ni extraer sus archivos. Sustituir las hipótesis por mediciones propias permitidas y datos de procedencia lícita; preservar la meta 1:1 sin inventar valores. Véase [protocolo de medición](../reference-macos27/MEASUREMENT_PROTOCOL.md).

Valores extraídos/reportados en la investigación previa del kit Sketch macOS 27; fuente exacta y revisión nativa pendientes. Radios de diseño NO son sigma gaussiano, píxeles físicos ni unidades de KWin/GLSL. Separar blur del fondo, blur de sombras y blur efectivo medido. Calibrar con patrones y perfiles de color.

| Liquid Glass | Radio claro/oscuro | Saturación C/O |
|---|---|---|
| Dock | 1/1 | 100/100% |
| Controles pequeños | 6/6 | 200/100% |
| Controles pequeños tintados | 6/6 | 100/100% |
| Notificaciones | 15/10 | 100/100% |
| Menús | 20/20 | 80/120% |
| Paneles medianos y grandes | 30/30 | 140/120% |
| Sidebar activa (tradicional) | 100/80 | 100/200% |
| Sidebar inactiva | 100/70 | 100/180% |
| Scroll edge (diseño) | 6/6 | 100/100% |

Materiales clásicos: radio de diseño común 60.
| Material | Tinte claro y alfa | Tinte oscuro y alfa | Saturación C/O |
|---|---|---|---|
| Ultra Thin | #ECECEC 38% | #292929 40% | 145/180% |
| Thin | #ECECEC 50% | #292929 49% | 145/190% |
| Regular | #ECECEC 63% | #2C2C2C 61% | 145/190% |
| Thick | #ECECEC 76% | #2C2C2C 71% | 200/190% |
| Ultra Thick | #ECECEC 88% | #2C2C2C 82% | 200/190% |

Dock: tinte luminosidad #4D4D4D 30% / #454545 50%, oscurecimiento #1A1A1A 10%, aclarado blanco 8%, distorsión 0.08, profundidad 0.9, radio esquinas 15. Menú: #E6E6E6 55% / #5A5A5A 50%, distorsión 0.3, profundidad 0.9, esquinas 12, sombra 30%. Barra superior: sin blur integral en kit, selección negro 8% / blanco 20%, radio selección 30, saturación 100/105%.

Sombras propuestas a calibrar: ventana activa clara y oscura con sidebar Y36 radio100 alfa40%; oscura sin sidebar Y16 radio33 alfa40%; inactiva Y16 radio32 alfa20%; menú Y4 radio24 alfa30%; popover claro Y18 radio46 alfa25%, oscuro Y18 radio48 alfa45%; utilidad clara Y5 radio20 alfa30%; notificación Y4 radio16 alfa10%.

Investigación independiente reportó platformContentGlass blurRadius 45, menú contextual efectivo ~6.8 pt, scroll edge 6 y saturación 125%, escala muestreo 0.25, lectura exterior ~12 pt. Son observaciones no reproducidas y posiblemente de diferentes etapas/implementaciones; no equivalencias.

## Implementación propuesta
Receta semántica tipada: id, schemaVersion, apariencia, tintes RGBA y blend, blurReference y unidad/origen, calibración backend, saturación/luminosidad, geometría, profundidad, distorsión, reflejo, sombras, fallback opaco y accesibilidad. Los parámetros del renderer deberán vivir en configuración propia validada. No introducir valores de referencia como constantes definitivas.


### SupraGlass Gaussian GLES candidate (IMPLEMENTED, CI pending)
New independent seventh EGL job compares two real separable FP32 shader passes (RGBA32F, clamp-to-edge) with the existing original SupraGlass f64 Gaussian implementation. Four nonuniform/constant/impulse/edge RGB patterns × sigma 0/1/4/12, actual fence/readback and bounded numeric tolerances (max linear error 3e-6, encoded sRGB code difference <=1). No reference design values, Apple assets, final material appearance, refraction, reflection, rounded geometry, hardware performance or macOS calibration claims. Uses only the existing Rust crate and experimental Mesa runtime; no new production dependency. Canonical DMA-BUF lease gate 49005598323 at ac1c3e2 all six jobs PASS, including job 150732320094: six leases and 12288 pixels, zero differences. Artifact 16629134757 independently downloaded (22723 bytes, 13 entries, CRC clean, SHA256 4b703ba32682ec9813b7b911df1525f0f5ba2cf3168faeec772f5c18dcf62790); reconstructed every actual 8192-byte RGBA readback and matched all six hashes. Previous DRM, Rust, optical, ingress and docs runs at ac1c3e2 PASS. Software Mesa, CPU-signalled explicit timeline with GL completion, no native GPU fence FD/zero-copy claim.


### SupraGlass Gaussian GLES candidate VERIFIED
[49006202416](https://github.com/SupraLINUX/SupraDesktop/actions/runs/49006202416) at b1372f7: all seven jobs PASS. Job 150734266793, artifact 16630501459 independently downloaded: 239403 bytes, 50 ZIP entries, CRC clean, SHA256 5711df217367fd8c64fa1851f83ac5d5d9a26dcc4f977448db70fe523860ad39. Recomputed separable convolution from f32 source/weights independently, verified all 16 readbacks and hashes (49152 pixels), maximum linear error against f64 Rust reference 3.34346280328468e-7, max 8-bit sRGB difference 0. Reconstructed f32 input convolution differs from f64 reference by at most 4.501027195402685e-8. Rust/Clippy, virtual DRM, optical and all 15 ingress lanes at b1372f7 PASS. Still software llvmpipe and synthetic reference; no macOS calibration or production material adoption. Refraction/dispersion/Fresnel, composition of actual material in dynamic session and native hardware remain next gates.


### SupraGlass material shader candidate (IMPLEMENTED, CI pending)
Eighth EGL job compares actual FP32 per-channel refraction, bilinear sampling, Fresnel, tint, reflection and coverage against existing Material::compose f64 oracle, eight synthetic cases including identity, achromatic/chromatic variants and clipped rounded shape. Geometry coverage/normals and Gaussian-filtered backdrop supplied by existing CPU reference, not GPU geometry or integrated blur pass. Explicit numeric gates, exact outside coverage, independent readback hashes. No Apple assets, calibration or approved visual tokens. Software llvmpipe only, no production dependencies.


### SupraGlass material shader VERIFIED
[49009623066](https://github.com/SupraLINUX/SupraDesktop/actions/runs/49009623066) at 5545eeb: all eight EGL jobs PASS. Material job 150745352399, artifact 16631459592 independently downloaded: 263058 bytes, 26 ZIP entries, CRC clean, SHA256 8c1ab5a05b1a70f927cf240bb8c94f623d29d268cf5eb709e8954974339886d2. Independently compared eight f32 readbacks to original f64 Material::compose output and verified each readback hash: 24576 pixels, maximum linear error 1.859847360563549e-7, max encoded sRGB difference 0; all 11656 outside-coverage pixels match raw source exactly. Geometry and Gaussian-filtered backdrop CPU-supplied; refraction/dispersion/Fresnel/tint/coverage shader verified, not fully integrated optics or calibrated macOS appearance. All Rust, DRM, optical, ingress and docs regressions at 5545eeb PASS. New concurrent DMA-BUF scene gate at de32bc8 in progress (49009827904). Software Mesa only, no hardware/native fence/zero-copy claim. No production dependencies.
