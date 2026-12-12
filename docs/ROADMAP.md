# Hitos y puertas de aceptación

Todos pendientes salvo creación de documentación fundacional (M00 parcial). No son promesas de fechas. Una puerta exige evidencia; si falla, mantener estado experimental.

| Hito | Entregable / puerta | Dependencias |
|---|---|---|
| M00 | Inventario, principios, ADR, fuentes, licencias, amenazas y criterios revisados | — |
| M01 | SupraLab con patrones deterministas, capturas, métricas y material de referencia | M00 |
| M02 | Compositor anidado, cliente Wayland, foco, entrada, resize y cierre | M00 |
| M03 | SupraGlass con blur, composición, sombras y refracción calibrables; fallback | M01, M02 |
| M04 | SupraUI con controles accesibles, tokens y acciones semánticas | M01, M02 |
| M05 | Desktop, Dock, barra superior, lanzamiento y registro de apps | M02–M04 |
| M06 | Spaces, Mission Control, Exposé, tiling, fullscreen, Stage Manager | M05 |
| M07 | Sesión nativa DRM/KMS, XWayland, escalado y bloqueo fail-closed | M02, M05 |
| M08 | Servicios, portales, búsqueda, notificaciones, control | M04, M05 |
| M09 | Files, Settings, Preview, Terminal, Monitor, Archive | M04, M08 |
| M10 | Matriz Qt/GTK/Electron/Flatpak/Steam/Wine | M07–M09 |
| M11 | Hardening, accesibilidad, rendimiento, recuperación, pruebas de permisos | M07–M10 |
| M12 | PKGBUILD, repositorio Arch congelado, imagen atómica y sesión/ISO experimental | M11 |
| M13 | Auditoría y 1.0 únicamente con aprobación y puertas satisfechas | M12 |

AI Ready transversal desde M00: catálogo y permisos en M01–M04; acciones nativas y supervisión en M05–M08; MCP, portales y sesión aislada validados antes de declarar AI Ready operativo. Cada módulo entrega API, pruebas negativas y accesibilidad junto a UI, no como tarea final.

Versiones tentativas 0.0.1 laboratorio, 0.1 compositor, 0.2 glass, 0.3 UI, 0.4 shell, 0.5 ventanas, 0.6 sesión, 0.7 servicios, 0.8 apps, 0.9 beta. No crear tags/releases automáticamente.

## Puertas de riesgo previas a expansión
[Matriz experimental](testing/EXPERIMENT_MATRIX.md): toolkit y a11y, render offscreen y composición, región blur, cliente externo, contrato de acción, ciclo de sesión y modelo de permisos. No esperar a M11 para identificar bloqueos estructurales; incorporar pruebas tempranas. La puerta M00 requiere resolver o registrar formalmente cada incertidumbre crítica; no exigir medición física completa para comenzar fixtures sintéticos.

## Dependencias S01–S15
Consultar [puertas](testing/SUBSYSTEM_VALIDATION.md) para ordenar experimentos por riesgo. S07/S06 antes de tokens dispersos; S04/S02 antes de shell masivo; S05/S08/S09 antes de Files; S11 desde compositor inicial; S12 con app registry; S14 y S15 no bloquean sesión básica. Licencias y AI Ready transversales.

## Plataforma A00/P16–P30
[Puertas](testing/PLATFORM_VALIDATION.md). Diagnóstico y event loop desde M01/M02; composición y memoria antes de efectos avanzados; IME/a11y/i18n en primer toolkit; registro antes de Dock y Applications; gestión de sesión y energía antes de despliegue; remoting externo y formato propio no bloquean núcleo.

## Track D — distribución oficial candidata
[D00–D12](distribution/VALIDATION.md) paralelo al escritorio, sin bloquear M01/M02. D00 arquitectura; D01–D04 construir base y probar actualización/rollback en VM; D05–D08 módulos y aplicaciones; D09–D12 seguridad, hardware, instalador, distribución. Ninguna imagen estable sin aprobación. No sustituir el proyecto SupraLINUX existente.

## Siguiente corte verificable
[Prototipos D00 y M01/M02](distribution/PROTOTYPE_GATES.md). No ampliar scope antes de obtener evidencia. Mantener contratos portables del escritorio y de SupraDeploy; prototipo de distribución no bloquea compositor anidado. Backend candidato Arkdep, Calamares frontend adaptado, ninguna selección definitiva ni release.

## Límites de integración
[Repositorios](architecture/REPOSITORY_BOUNDARIES.md) y [laboratorio](testing/VALIDATION_LAB.md). M12 escritorio entrega paquete/integración reproducible; track D entrega imagen/ISO y release de distribución. Evitar que M12 obligue al escritorio a depender de Arkdep. Medición macOS nativa pendiente, fixtures sintéticos pueden comenzar.

## Separación ratificada
Track D se ejecuta en [SupraLINUX](https://github.com/SupraLINUX/SupraLINUX/blob/docs/m00-import/docs/distribution/VALIDATION.md), con CI y releases propios. M12 solo empaquetado/integración portable de escritorio. No bloquear compositor por distro ni viceversa. Nombre definitivo SupraLINUX; repositorio de la organización ya existente.

## Inicio de M01 — 2026-11-25
Workspace Rust, supra-geometry y supra-lab implementados como primer corte CPU; CI verifica tests, determinismo y artefactos. No implica M01 PASS ni fidelidad macOS. [Laboratorio](../tools/supra-lab/README.md). Licencia pendiente antes de importar dependencias.

M01 second increment: CPU Gaussian reference and local G2 cubic candidate, independent geometry/glass crates and three deterministic fixtures. CI pending. M01 full gate and M02 still pending.

## M01 evidence / M02 backend-independent preparation
[Run 45869337260](https://github.com/SupraLINUX/SupraDesktop/actions/runs/45869337260): 64 CPU incremental frames identical to full redraw; 414466 vs 1572864 stage-pixel evaluations, unchanged frame zero. No performance or GPU claim. M02 preparation: original dependency-free supra-window crate for toplevel lifecycle, internal configure token, commit, stacking, explicit activation, advisory close, unmap and destroy. Tests pending. Not an actual Wayland compositor, not M02 PASS. Smithay/license review remains open.

## M02 — Reference environment probe
[Run 45872169105](https://github.com/SupraLINUX/SupraDesktop/actions/runs/45872169105): SupraWindow lifecycle, existing workspace, Clippy and fixtures PASS. New independent Wayland lab runs packaged Weston headless/Pixman with an isolated runtime socket and external SHM client. Requires globals, per-object xdg configure/ack, non-null buffer attach/commit and a frame callback; emits trace and package versions. This validates reference infrastructure only, not SupraCompositor. No source or runtime dependency adopted; Smithay and license decisions remain open. CI pending.

## M02 — Smithay candidate lab
[Run 45934029405](https://github.com/SupraLINUX/SupraDesktop/actions/runs/45934029405): real external Weston/SHM trace PASS. Added isolated upstream Smallvil build and nested runtime at Smithay v0.7.0 commit a166cf4c94b5aedc332a65aa1dd753e8148829c3. Collect dependency/feature inventory, generated lock and toolchain; use existing trace validator. Does not import code into the project or select final backend. CI pending; license ratification and transitive review remain required.

## M02 — Upstream candidate PASS and multiple real clients
[Run 45998105413](https://github.com/SupraLINUX/SupraDesktop/actions/runs/45998105413): exact Smallvil revision built and served a real nested SHM client; configure/commit/frame evidence PASS. Added a reusable two-client test to both external reference backends: wait for real frame evidence on two independent connections, terminate one, record surviving client's callback count after exit, require at least three additional callbacks and both servers alive. Logs and JSON record actual counts. Not a security isolation or GPU test and not own compositor. CI pending. License audit/ratification still required before integrating Smithay into own runtime.

## M02 — Window lifecycle correction
The external Weston and Smallvil multiclient runs [45998837761](https://github.com/SupraLINUX/SupraDesktop/actions/runs/45998837761) and [45998837793](https://github.com/SupraLINUX/SupraDesktop/actions/runs/45998837793) passed. Correct backend-independent configure ordering, bounded backpressure, optional size hints and advisory close in SupraWindow, with regression tests; see [Wayland specification](specifications/WAYLAND_SPEC.md). CI pending. M02 is not complete, license and backend adoption remain open.

## M02 — Connection lifecycle preparation
[Run 46014792298](https://github.com/SupraLINUX/SupraDesktop/actions/runs/46014792298): nested reference runtime PASS under 1.100.0; offline cargo check with the same lock on Rust 1.88.0 exit 0, not a runtime test of 1.88. Keep workspace Rust unchanged. Original connection-scoped window dispatch and disconnect cleanup implemented in separate SupraWindow module, no external dependencies. Tests pending. Runtime adoption and license ratification remain open.

## M02 — Connection model PASS and pinned lab resolution
[Run 46020408962](https://github.com/SupraLINUX/SupraDesktop/actions/runs/46020408962): workspace tests, Clippy and deterministic fixtures PASS with connection dispatch and disconnect tests. Reference dependency resolution hash now gated against reviewed artifact; build/run on workspace Rust 1.88.0 instead of check-only, CI pending. This is the final outstanding toolchain runtime question, not own compositor implementation. Own license ratification and adoption review remain required.

## M02 — Rust runtime PASS / dependency evidence
[Run 46027514910](https://github.com/SupraLINUX/SupraDesktop/actions/runs/46027514910): exact reviewed lock and actual nested Smallvil runtime with Rust 1.88.0 PASS, two clients and survivor progress. Preserve workspace Rust; new crate license-file/native link inventory CI pending. License decision remains PROPOSED and no dependency adopted.

## M02 — Wire serial translation preparation
Original, dependency-free WireWindows adapter maps backend-supplied uint32 configure serials to internal u64 tokens, preserves FIFO across wrap, clears pending mappings with surface/connection lifecycle, tests invalid serial and queue backpressure. See Wayland specification. CI pending, not a real compositor or license adoption.

## M02 — Wire adapter PASS / buffer ledger
[Run 46032784564](https://github.com/SupraLINUX/SupraDesktop/actions/runs/46032784564): workspace tests, Clippy and deterministic fixtures PASS, including serial adapter. New original buffer ownership/retirement ledger with connection-scoped object reuse, trusted completion and disconnect tests. No actual graphics import, GPU fence or protocol runtime yet. CI pending.

## M02 — Buffer ledger PASS / surface state contract
[Run 46043642471](https://github.com/SupraLINUX/SupraDesktop/actions/runs/46043642471): workspace tests, Clippy and deterministic fixtures PASS including buffer ledger. Add original pure pending/current surface state, preview, commit generations, explicit detach vs unchanged, integer scale/transform and frame request handoff/discard. Tests pending. Actual transport, role validation, presentation scheduler and renderer remain to integrate. No external dependency or license adoption.

## M02 keyboard subgate
Pure delivery policy implemented experimentally; tests pending CI. Real wl_keyboard keymap/focus/held-state trace, physical input, IME and production seat remain NOT_RUN. See [Wayland specification](specifications/WAYLAND_SPEC.md). No milestone completion claimed.

M02 keyboard wire subgate VERIFIED at d9bd7a9, [46632774298](https://github.com/SupraLINUX/SupraDesktop/actions/runs/46632774298): two private real clients, keymap and 14 ordered non-keymap events. Full seat and physical input remain NOT_RUN; no M02 completion claim.

M02 combined private seat v1 subgate VERIFIED at 9a208e3 ([46634660787](https://github.com/SupraLINUX/SupraDesktop/actions/runs/46634660787)): one seat with independent keyboard and pointer focus, 27 real wire events and prior seven modes unchanged. Dynamic client/resource lifecycle, physical devices and full seat remain NOT_RUN. No milestone completion claimed.

M02 dynamic surface connection subgate VERIFIED at 36a035a ([46644884355](https://github.com/SupraLINUX/SupraDesktop/actions/runs/46644884355)), three concurrent/four total real connections, repeated protocol IDs and distinct canonical windows. Seat resource replacement gate IMPLEMENTED pending CI. No M02 completion claim.

M02 bounded seat reconnect VERIFIED at c9c8e14 ([46646013028](https://github.com/SupraLINUX/SupraDesktop/actions/runs/46646013028)); all ten modes PASS, 22 input events, 168960 exact pixels. Multi-toplevel connection subgate IMPLEMENTED, validation pending. No milestone completion claimed.

M02 bounded multi-toplevel connection subgate VERIFIED at 02322a1 (job 142666983466 in [46654443717](https://github.com/SupraLINUX/SupraDesktop/actions/runs/46654443717)); one client, three toplevel lifetimes, independent retirement and final disconnect of both survivors, 92160 exact pixels. At observation integrated regression still running. Seat with multiple surfaces and shared buffer lifetime remain NOT_RUN. No M02 completion claim.

M02 all eleven previous ingress modes PASS at 02322a1; shared SHM backing + actual buffer destruction subgate IMPLEMENTED pending CI. No M02 completion claim.

M02 shared backing and used-resource destruction gate VERIFIED at 6d29a93 (job 142697415765 in [46663031758](https://github.com/SupraLINUX/SupraDesktop/actions/runs/46663031758)); 107520 exact RGB pixels; real mapped window survives released buffer destruction and another window's retirement. Full matrix pending at observation. Multi-surface seat and asynchronous/GPU backing remain NOT_RUN; no milestone completion claim.

M02 all twelve prior ingress modes PASS at 6d29a93; surface-scoped seat subgate IMPLEMENTED pending CI. No M02 completion claim.

M02 all thirteen real ingress modes PASS at 48ac75b, including same-client multi-surface seat (35 events, 92160 exact pixels). Experimental generic asynchronous backing leases IMPLEMENTED pending Rust CI; not yet connected to real ingress or GPU. No M02 completion claim.

M02 standalone generic lease gate PASS at 7d3c2cc (four tests, geometry 142764699493 and all thirteen real ingress modes). Canonical async logical commit adapter IMPLEMENTED pending CI. Actual Wayland import and device fences NOT_RUN. No milestone completion claim.

M02 canonical AsyncCoordinator tests PASS at 25f632f, all thirteen ingress modes PASS. Fourteenth real async-buffers subgate IMPLEMENTED pending CI; copied SHM only. No milestone completion claim.

M02 real copied-SHM async wire gate PASS at 262cab2 (46874135884 job 143435762941). Five distinct imports 76800 exact pixels, two releases, five callbacks, three retired leases. Evidence-only correction removes redundant image count; follow-up CI pending. GPU synchronization still NOT_RUN.

M02 corrected real async subgate 2654228 PASS (14/14, 76800 exact pixels). Retained actual SHM reference subgate IMPLEMENTED pending CI on Wayland >=1.24. No milestone completion claim.

M02 retained-SHM fifteen-mode matrix PASS at 59e1e54. Virtual DRM PRIME and CPU-signalled syncobj timeline capability gate IMPLEMENTED pending CI (not a GPU fence or Wayland DMA-BUF importer). Optical readback PASS, cancelled nested-output retried. No milestone completion claim.

Virtual DRM capability gate 46907961397 PASS at 975ab2f: actual PRIME export/import + 8192 bytes, real CPU-signalled syncobj timeline timeout/signal/query. Optical retry PASS. Wayland DMA-BUF protocol integration and device fences remain NOT_RUN.

Virtual DRM capability PASS. Real linux-dmabuf v3 create/create_immed fd transfer and retained backing subgate IMPLEMENTED pending CI. Surface commit and explicit sync NOT_RUN; no M02 completion claim.

M02 DMA-BUF fd transfer at d2a2ff8 VERIFIED ([46924392737](https://github.com/SupraLINUX/SupraDesktop/actions/runs/46924392737)), 16384 retained bytes. New bounded bare wl_surface commit/CPU consumption/release subgate IMPLEMENTED pending CI; not canonical Rust commit integration, presentation, explicit synchronization or GPU. No milestone completion claim.

M02 bare DMA-BUF wl_surface commit and CPU consumption/wire release VERIFIED at 207e214 ([47992427311](https://github.com/SupraLINUX/SupraDesktop/actions/runs/47992427311)), 8192 committed CPU bytes. Canonical Rust lease integration, presentation, explicit sync and GPU NOT_RUN. No milestone completion claim.

M02 real XDG DMA-BUF canonical AsyncCoordinator OwnedFd lease subgate IMPLEMENTED pending CI; no persistent compositor, explicit sync, GPU or presentation claim.

M02 XDG real DMA-BUF OwnedFd canonical lease and release VERIFIED at b13cfc6 ([48124749305](https://github.com/SupraLINUX/SupraDesktop/actions/runs/48124749305), job 147684636407), 8192 lease bytes and all five cases PASS. Rust CI PASS. Persistent compositor, explicit sync, GPU and presentation NOT_RUN. No milestone completion claim.

M02 previous real DMA-BUF, Rust, ingress and optical regressions PASS at b13cfc6. Explicit syncobj v1 single-commit CPU-signalled timeline and canonical lease subgate IMPLEMENTED pending CI; not GPU fences/presentation or full protocol support.

M02 explicit syncobj v1 CPU timeline VERIFIED at 6483782 ([48141185319](https://github.com/SupraLINUX/SupraDesktop/actions/runs/48141185319)), six cases PASS. New persistent canonical worker across two real commits with rewritten buffer IMPLEMENTED pending CI; multi-client, GPU fences and presentation NOT_RUN.

M02 single persistent canonical Rust worker across two real XDG commits and buffer rewrite VERIFIED at ea13493 ([48436890567](https://github.com/SupraLINUX/SupraDesktop/actions/runs/48436890567)), all seven cases PASS. Multi-client persistent transport, device fences and presentation NOT_RUN; no milestone completion claim.

M02 single-display two-client real DMA-BUF canonical ownership/lifecycle subgate IMPLEMENTED pending CI; no full compositor or GPU milestone claim.

M02 eight-case DMA-BUF gate VERIFIED at 4266f70 ([48452656010](https://github.com/SupraLINUX/SupraDesktop/actions/runs/48452656010)), schema 6 separate multiclient 16384 retained/committed bytes, eight scenarios PASS. Device fences, presentation and production import false. First original dynamic transport adapter subgate IMPLEMENTED pending CI, not a full compositor or new production dependency. M02 remains open.

Dynamic transport candidate 301205d resolution BLOCKED (48570697230), actual Rust transport NOT_RUN. Separate exact experimental resolution and inventory gate pending; historical Smithay baseline unchanged. M02 remains open.

Dynamic transport gate VERIFIED at 1fa609d. XDG canonical leases and CPU composition readback subgate IMPLEMENTED pending CI. M02 remains open; next nested output presentation, input/resize and backend decision.

Dynamic XDG/CPU composition [48620278190](https://github.com/SupraLINUX/SupraDesktop/actions/runs/48620278190) at b826c2e, job 149416331916 PASS; docs 48620278428 PASS. Independently downloaded [artifact 16439453424](https://github.com/SupraLINUX/SupraDesktop/actions/runs/48620278190/artifacts/16439453424): 119865 bytes, 68 ZIP entries CRC clean, SHA256 652a59f8ff6edd83f7c9c3eefafc5b0e8caae263a231d8c61cb3903a4f9a5038 matches metadata. Transport-only report byte-identical to prior schema 1; schema 2 XDG report verifies four real commits/leases (surface wire 3, buffer wire 10 reused, generations 2/2/3/2, configure serials 1/2/3), seven exact CPU RGBA frames of 12288 bytes each (86016 total), release after frame readback, dynamic survivor and final cleanup. Candidate lock 5788 bytes sha256 85c031ead3076728e5f8d31bb890cb19287703fd6de83d0df1e4e3f448b2a23f, 23 registry entries, Linux inventory 21, no missing license expressions/texts, audit still incomplete. No GPU or actual outer Wayland presentation, focus/resize, full compositor, production dependency adoption or M02 completion. Next gate: feed this live composition to a private outer Wayland output with actual presentation/readback; do not rebuild the transport or add unrelated fixtures.

M02 live dynamic XDG → private Weston output gate IMPLEMENTED pending CI. Focus/input/resize, protocol/backend selection and GPU remain open.

M02 live dynamic XDG → private Weston output PASS at 867852b. Actual configure/ack and resize using imported geometry IMPLEMENTED pending CI. Focus/input, general shell, production backend and GPU remain open.

M02: live resize PASS; synthetic input through canonical hit-test/pointer policy and real wl_pointer wire delivery with visible raise PASS at 9c79943. Next: real outer seat events and keyboard/activation, then interactive resize; M02 remains open, production backend not selected.

M02: real outer Wayland pointer callback → canonical inner focus and visible composition PASS at baf294f; runner-only virtual stimulus. Next keyboard/activation and combined interactive resize, then GPU; production backend not adopted and M02 remains open.

## M02 — Shared keyboard focus boundary (CI pending)
Reuse the existing Keyboard delivery cursor and seat-held keys/modifiers on both CpuCoordinator and leased commit Coordinator via the read-only FocusView. No duplicate focus authority, dependency or transport change. The new leased-path regression covers A to B focus transfer with held keys, B disconnect with no dead-resource leave, unfocused release, new C connection reusing wire object numbers, invalid input without consuming focus transition, and live unmap. Source: https://wayland.freedesktop.org/docs/html/apa.html (wl_keyboard enter, leave, key, modifiers). This is a prerequisite for the dynamic host keyboard lane; actual keymap FD, outer/inner wire delivery and xdg activated configure/ack remain NOT_RUN in that lane. Prior six lanes are retained.


## M02 — Actual host keyboard PASS
[48872689048](https://github.com/SupraLINUX/SupraDesktop/actions/runs/48872689048), transport job 150293107626 at f3eddec: all seven lanes PASS. [Artifact 16566509742](https://github.com/SupraLINUX/SupraDesktop/actions/runs/48872689048/artifacts/16566509742) independently downloaded: 245062 bytes, 300 ZIP entries, CRC clean, SHA256 bacbfb1978ef5433bf06c5368fbf21233b2119d1b84c38a8c7cdd93f87d4a394. Four actual host/A/B/C keymaps equal byte-for-byte, 64756 bytes, SHA256 0d85090e60f3253966b10e8bfbae1ddefc36cc696f8904226fcd465e8ecd111b. Eight observed outer keyboard key/modifier events, nine pointer events, held Shift transferred at B enter after A disconnect; A callbacks E empty/M0/K42 down/M1, B E42/M1/K42 up/M0/K30 down/up, C E empty/M0/K48 down/up. Outer final leave not forwarded. Eight captured RGB regions independently re-compared (24576 pixels, zero differences). Workspace Rust/Clippy 48872420216 and 15 ingress lanes 48872420406 passed at 462473e before the narrow build correction. XDG activated/unactivated state, live focus transfer between two simultaneously alive clients in this lane, general keymap/focus changes, physical input and GPU NOT_RUN. Next: actual XDG state configure/ack for a live focus transfer, then interactive resize. No production dependency adopted or M02 closure.


### M02 live XDG activation PASS
[48905256832](https://github.com/SupraLINUX/SupraDesktop/actions/runs/48905256832), job 150406392512 at 7d59538: 8/8 lanes PASS. [Artifact 16585327143](https://github.com/SupraLINUX/SupraDesktop/actions/runs/48905256832/artifacts/16585327143), downloaded independently: 309507 bytes, 355 ZIP entries, CRC clean, SHA256 44261ced1e4148fa203caaa7cc73fe825253416e7189369f33b7bc84d3031a43. Independently compared all nine PNG crop RGB pixels to RGBA source: 27648 pixels, zero differences. Frame 4 exactly restores frame 2, eight unique frame hashes. A activation serial 3/generation 3; A deactivation serial 4/generation 4; B activation serial 5/generation 3; C activation serial 7/generation 3, all 64x32 state-only commits. Actual keyboard A leave and B enter with Shift held before A retirement, surviving B focus verified. Four attachment commits, four activation commits, no new lease on activation. Ingress 15/15 [48905256817](https://github.com/SupraLINUX/SupraDesktop/actions/runs/48905256817), optical/readback [48905256826](https://github.com/SupraLINUX/SupraDesktop/actions/runs/48905256826) PASS. This proves bounded fixture state representation, not xdg-activation token protocol, generic production role state, physical input/GPU. Next M02 lane: actual interactive resize with authorized grab, pointer-derived geometry and configure/ack/commit, preserving independent prior gates.


### Interactive resize gate PASS
Core tests for all eight edges, extreme coordinates, press identity/serial authorization and retirement passed, with workspace tests and Clippy -D warnings at 33e648a ([48906821445](https://github.com/SupraLINUX/SupraDesktop/actions/runs/48906821445)). Real right-edge Wayland negotiation and compositor device-focus transfer passed all nine lanes at 243d9ee ([48906748748](https://github.com/SupraLINUX/SupraDesktop/actions/runs/48906748748), job 150411528987), then again at 33e648a ([48906821599](https://github.com/SupraLINUX/SupraDesktop/actions/runs/48906821599), job 150411784756). Original refinement artifact 16586173237 independently checked: 326783 bytes, 399 ZIP entries, CRC clean, SHA256 e4d7824fcbb799239b5e5f71097bd5cf2d4ccb2e29e0b48ddbfe05844c28f222; eight actual PNG crops compared to source RGBA, 24576 pixels, zero differences. B received pointer enter, button press, leave, and new enter after release; no client motion/release during capture. One accepted resize request and three rejections, actual width 64 to 48 at generation 3, final non-resizing state-only commit generation 4. Optical and virtual DRM regressions PASS at 33e648a; ingress 15/15 jobs PASS at observation. Bounded one-button right-edge fixture, not full interactive production handling, cursor/decorations, all-edge wire integration, multiple pending configure negotiation or GPU presentation. Next: integrate the reviewed GPU renderer candidate under independent readback/ownership gates, preserving existing CPU oracle and not adopting dependencies without the existing review.


### Parallel graphics gates PASS
At 672f1f8, [48982377029](https://github.com/SupraLINUX/SupraDesktop/actions/runs/48982377029) shader-reference and dynamic PASS; CPU regression [48982376931](https://github.com/SupraLINUX/SupraDesktop/actions/runs/48982376931) PASS. Independently downloaded artifacts 16620720752 (12176 bytes, 31 ZIP entries, SHA256 a7321343a4e5c00b319b62a699ed99cc9e27f46c2e6fa5f7ad1047c10230649e) and 16620041710 (141394 bytes, 138 entries, SHA256 01a347c295fa41f69cdacb154bd0f4b6ac31bbfd0600224ff0dea9149904ddce), both CRC clean. Independent reconstruction from raw input scenes verified 21504 shader pixels; comparison of all eight GLES/CPU/outer Weston captures verified 24576 pixels. At ac1646d, [48982658816](https://github.com/SupraLINUX/SupraDesktop/actions/runs/48982658816) shader-reference, dynamic and resource-lifecycle all PASS. Artifact 16620028011 (34155 bytes, 66 entries, SHA256 bfeb07d8c09c09a9e8e2d70effd4e618d63fae5dd1e90686939822f415d21c15) downloaded independently, CRC clean, recomputed 32 raw input scenes (98304 pixels, zero differences and matching per-frame SHA256), one context, 40 source texture retirements, 32 fences, final target retirement. EGL advertises DMA-BUF import, not Android native fence sync; actual DMA-BUF import/native fence export remain NOT_RUN. No physical GPU, zero-copy, production adoption, GPU memory or performance claim. Persistent dynamic worker is the next integration step; keep separate CPU and shader oracles. ADR-0006 still PROPOSED.


### Persistent dynamic EGL verified; real virtual PRIME/EGL probe pending
At 890e29c, EGL run 48997624536 all four jobs PASS, CPU transport run 48997624545 PASS. Artifact 16626861521 independently downloaded: 139221 bytes, 128 entries, CRC clean, SHA256 57f4daf65da173247c023349bbb0663f57e48ecfd9e757a60982929d2fd2daaf. Independently compared all eight actual host capture crops against the GLES and CPU RGBA files, 24576 pixels zero differences. One llvmpipe EGL context, ten texture imports/retirements, eight completed fences, clean worker exit. New actual virtual DRM PRIME to EGLImage gate at a11c6ff pending 48998169970; existing virtual DRM regression 48998170004 also launched. No physical GPU, native fence or zero-copy claim; unsupported extension/format remains BLOCKED. ADR-0006 PROPOSED.


### Actual virtual PRIME/EGL import PASS
At a11c6ff, [48998169970](https://github.com/SupraLINUX/SupraDesktop/actions/runs/48998169970) all five jobs PASS, including virtual-dmabuf-import job 150708237652. Existing virtual DRM and Wayland DMA-BUF regression [48998170004](https://github.com/SupraLINUX/SupraDesktop/actions/runs/48998170004) both PASS. Artifact 16626608797 independently downloaded: 20561 bytes, 9 entries, CRC clean, SHA256 f5ea0226b7c382b7f7b1b755a3ee170604939a13f201e61867f1632c385ffdfa. Reconstructed independent nonuniform reference and compared the actual 8192 serial RGBA bytes (2048 pixels, zero differences; SHA256 e95d930686177375f8a451645ac76dbfb77f778256dd5ca67165885cf15bd4dd). Mesa llvmpipe successfully imports the real linear virtual DRM DMA-BUF, retains it after closing producer FD and GEM, samples the texture after destroying EGLImage, completes GL fence and retires objects. No zero-copy, hardware acceleration, native fence FD or direct Wayland DMA-BUF/GLES compositor integration claim. Next integrate lease-bound real DMA-BUF imports with the existing canonical coordinator; independent CPU oracle remains. ADR-0006 PROPOSED.


### SupraGlass Gaussian GLES candidate (IMPLEMENTED, CI pending)
New independent seventh EGL job compares two real separable FP32 shader passes (RGBA32F, clamp-to-edge) with the existing original SupraGlass f64 Gaussian implementation. Four nonuniform/constant/impulse/edge RGB patterns × sigma 0/1/4/12, actual fence/readback and bounded numeric tolerances (max linear error 3e-6, encoded sRGB code difference <=1). No reference design values, Apple assets, final material appearance, refraction, reflection, rounded geometry, hardware performance or macOS calibration claims. Uses only the existing Rust crate and experimental Mesa runtime; no new production dependency. Canonical DMA-BUF lease gate 49005598323 at ac1c3e2 all six jobs PASS, including job 150732320094: six leases and 12288 pixels, zero differences. Artifact 16629134757 independently downloaded (22723 bytes, 13 entries, CRC clean, SHA256 4b703ba32682ec9813b7b911df1525f0f5ba2cf3168faeec772f5c18dcf62790); reconstructed every actual 8192-byte RGBA readback and matched all six hashes. Previous DRM, Rust, optical, ingress and docs runs at ac1c3e2 PASS. Software Mesa, CPU-signalled explicit timeline with GL completion, no native GPU fence FD/zero-copy claim.


### SupraGlass Gaussian GLES candidate VERIFIED
[49006202416](https://github.com/SupraLINUX/SupraDesktop/actions/runs/49006202416) at b1372f7: all seven jobs PASS. Job 150734266793, artifact 16630501459 independently downloaded: 239403 bytes, 50 ZIP entries, CRC clean, SHA256 5711df217367fd8c64fa1851f83ac5d5d9a26dcc4f977448db70fe523860ad39. Recomputed separable convolution from f32 source/weights independently, verified all 16 readbacks and hashes (49152 pixels), maximum linear error against f64 Rust reference 3.34346280328468e-7, max 8-bit sRGB difference 0. Reconstructed f32 input convolution differs from f64 reference by at most 4.501027195402685e-8. Rust/Clippy, virtual DRM, optical and all 15 ingress lanes at b1372f7 PASS. Still software llvmpipe and synthetic reference; no macOS calibration or production material adoption. Refraction/dispersion/Fresnel, composition of actual material in dynamic session and native hardware remain next gates.


### SupraGlass material shader VERIFIED
[49009623066](https://github.com/SupraLINUX/SupraDesktop/actions/runs/49009623066) at 5545eeb: all eight EGL jobs PASS. Material job 150745352399, artifact 16631459592 independently downloaded: 263058 bytes, 26 ZIP entries, CRC clean, SHA256 8c1ab5a05b1a70f927cf240bb8c94f623d29d268cf5eb709e8954974339886d2. Independently compared eight f32 readbacks to original f64 Material::compose output and verified each readback hash: 24576 pixels, maximum linear error 1.859847360563549e-7, max encoded sRGB difference 0; all 11656 outside-coverage pixels match raw source exactly. Geometry and Gaussian-filtered backdrop CPU-supplied; refraction/dispersion/Fresnel/tint/coverage shader verified, not fully integrated optics or calibrated macOS appearance. All Rust, DRM, optical, ingress and docs regressions at 5545eeb PASS. New concurrent DMA-BUF scene gate at de32bc8 in progress (49009827904). Software Mesa only, no hardware/native fence/zero-copy claim. No production dependencies.


### Concurrent canonical DMA-BUF scene VERIFIED
At de32bc8, integrated EGL job 150746011471 in [49009827904](https://github.com/SupraLINUX/SupraDesktop/actions/runs/49009827904) PASS. Real two-client leases rendered together in one context before A release; B alone after A disconnect before B release. Artifact 16631522909 independently downloaded: 24166 bytes, 14 ZIP entries, CRC clean, SHA256 4b9dab490819f657f014172280240f5ee44bf8fd1b27b99aac903a6fd5eea6eb. Reconstructed both nonuniform 96x32 RGBA scenes from fixture byte formula, verified all 6144 pixels exactly and both hashes. Existing per-lease and wire oracle PASS. Software llvmpipe, fixed linear XRGB, fresh context per scene, no physical GPU, host presentation, native fences or zero-copy claim. Next integrate optical material passes and scene presentation rather than grow isolated variants.
