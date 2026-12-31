# Subtexto: guía para agentes

Editor de subtítulos local para Windows: servidor Rust, ventana Tauri e interfaz en
HTML/CSS/JavaScript sin framework. FFmpeg y Whisper.cpp procesan los medios.
Esta guía es común a todos los agentes que trabajen en el repositorio.

## Mapa

- `crates/subtexto-core/src`: servidor, proyectos, medios, subtítulos y silencios.
- `src-tauri/src`: ventana de escritorio y actualizador firmado.
- `ui`: editor. `studio.js` es el principal; los modelos sin DOM están en `*-model.js`.
- `tests`: pruebas Node de los modelos. `scripts`: pruebas de navegador y utilidades.

Leer según la tarea: `CONTRIBUTING.md` (flujo), `docs/PROJECTS.md` (persistencia),
`docs/UPDATES.md` (actualizador), `docs/MODELS.md` (modelos descargables),
`docs/FONTS.md` (fuentes), `docs/ROADMAP-NEXT.md` (versión 1.6) y `RELEASING.md` (publicación).

## Reglas del producto

- Todo funciona en local. No añadir cuentas, inicio de sesión ni autenticación.
- No perder proyectos ni ediciones. Mantener compatibles los datos existentes; si
  cambia un formato guardado, incluir la migración y su prueba.
- Conservar las correcciones manuales, los tiempos de palabra y el video original.
- La vista previa y el MP4 deben coincidir en fuente, posición y resaltado.
- Los textos de la interfaz y la documentación van en español.

## Comandos

Usar los scripts de Node: localizan el Rust incluido en `.tools`, que no está en PATH.

| Cambio | Comprobación |
| --- | --- |
| Siempre | `node scripts/cargo.cjs fmt --all -- --check` y `node --test tests/*.test.mjs` |
| Rust | `node scripts/cargo.cjs clippy --workspace --all-targets --locked -- -D warnings` y `node scripts/cargo.cjs test --workspace --locked` |
| Editor o exportación | `npm run test:ui` |
| Silencios | `npm run test:silence` |
| Importación, progreso o errores | `npm run test:progress` |
| Proyectos o guardado | `npm run test:projects` |
| Selector de modelo | `npm run test:models` |
| Actualizaciones | `npm run test:updates` |
| Transcripción o medios | `npm run test:media` (no se ejecuta en CI) |

Ejecutar solo lo que corresponde al cambio. Informar de los fallos y de las pruebas
omitidas; no dar por hecho lo que no se comprobó.

## Trabajo por tarea

1. Un issue, una rama desde `main` actualizado y un solo agente que la edita.
2. Leer el issue y sus criterios. Si la tarea es grande, acordar antes un plan corto
   y dejarlo en el issue para que otro agente pueda continuar.
3. Hacer el cambio mínimo, con una prueba de regresión para cada fallo corregido.
4. Comprobar, revisar el diff completo y completar la plantilla de la PR.
5. Al detener una tarea a medias, anotar en la PR qué está hecho, qué falta y qué
   pruebas pasaron.

**Regla de oro:** commits, ramas, PR, issues, comentarios y releases van sin firma de
agentes: nada de `Co-Authored-By`, "Generated with" ni nombres de herramientas de IA.

Pedir autorización al propietario antes de integrar una PR, publicar un release,
cambiar ajustes de GitHub o borrar datos o ramas. No hacer push directo a `main`.

Para trabajar en dos ramas a la vez: `npm run worktree -- <rama>`. Dos agentes nunca
editan la misma carpeta al mismo tiempo.

## Revisión

Revisa quien no escribió el cambio: el otro agente o, si no está disponible, una sesión
nueva sin el contexto de la implementación. Una pasada por versión final. Señalar solo
problemas comprobables, con archivo, línea y el caso que falla. Priorizar:
pérdida de datos, desincronización de subtítulos, diferencias entre vista previa y
exportación, operaciones simultáneas o canceladas, y criterios del issue sin cumplir.
Omitir preferencias de estilo. Si no hay problemas, decirlo.
