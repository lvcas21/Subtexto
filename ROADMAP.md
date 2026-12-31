# Roadmap de Subtexto

Plan activo: [Version 1.6 — precisión, navegación y marca](docs/ROADMAP-NEXT.md),
[issue #26](https://github.com/lvcas21/Subtexto/issues/26). Prioridad 1: precisión
del texto reconocido y sincronización. Plan registrado; funcionalidades pendientes.
[Project Version 1.6](https://github.com/users/lvcas21/projects/2). El primer Project
conserva la entrega anterior descrita a continuación.

## Entrega anterior: Subtexto 1.5.0

Estado de la entrega anterior: **completada y publicada en Subtexto 1.5.0.**

[Descargar la versión 1.5.0](https://github.com/lvcas21/Subtexto/releases/tag/v1.5.0).
Las implementaciones se integraron en las PR #13, #14 y #16–#24, con cuatro checks
obligatorios antes de cada squash. Las fuentes y diseños priorizan lectura sobria,
según la preferencia confirmada. Los merges a main no publican releases.

La [validación de instalador y actualización real](https://github.com/lvcas21/Subtexto/actions/runs/52200777752)
probó migración desde 1.4, recursos instalados de Whisper/FFmpeg, rechazo de descarga
interrumpida y archivo alterado, instalación NSIS, reinicio y conservación de datos.
El release reutiliza el instalador exacto aprobado: el commit probado y el de
integración tienen el mismo árbol de código. Incluye informe, procedencia, firmas
y checksums. La versión 1.4 requiere esta primera instalación manual del EXE.

Fecha: 27 de diciembre de 2026, America/Santiago.

Base de referencia: versión **1.4.0**, commit `e67efe5`. La tabla de situación describe esa versión base. El progreso actual se consulta en GitHub Projects.

## Alcance acordado

1. Ajustar el inicio y el final de un subtítulo arrastrando sus bordes en la línea de tiempo.
2. Botón **Revisar actualizaciones**, aviso superior de nueva versión e instalación desde la app.
3. Tipografías y diseños de subtítulos con una identidad visual más adecuada para video y redes sociales.
4. **Varios proyectos independientes, con un video por proyecto**, confirmado por el usuario. Cada proyecto conserva su propio texto, tiempos, estilo y ediciones. Una línea de tiempo con varios videos queda fuera de este alcance.
5. Retirar el backend Node y el empaquetado Electron de las primeras versiones, conservando la aplicación Rust/Tauri y sus recursos activos.

## Qué existe hoy y qué falta

| Área | Situación comprobada | Cambio previsto |
| --- | --- | --- |
| Línea de tiempo | `renderClips()` permite mover el bloque completo. Los tiempos también se editan con campos numéricos. | Añadir bordes de recorte sin confundirlos con el movimiento del bloque. |
| Actualizaciones | Se distribuye un instalador NSIS mediante releases privados de GitHub. No hay plugin de actualización ni feed configurado. | Incorporar actualización firmada, canal de descarga, aviso y flujo de instalación. |
| Fuentes | Arial, Verdana, Georgia, Trebuchet MS, Courier New e Impact dependen de fuentes del sistema. Inter y Manrope se usan en la interfaz. | Incluir un catálogo visual de fuentes para subtítulos y usar los mismos archivos en vista previa y exportación. |
| Proyectos | Rust ya crea carpetas y UUID por importación. La edición activa se guarda principalmente en una única clave `subtexto-project-v1` de `localStorage`. | Persistir cada proyecto en Rust y ofrecer biblioteca, creación y reapertura. |
| Código anterior | Siguen presentes `resources/app/server.cjs`, `resources/app/lib/*.cjs`, `resources/app/desktop/main.cjs`, un manifiesto antiguo y referencias `legacy`. | Eliminar lo obsoleto y reorganizar las rutas de interfaz, recursos y pruebas. |

## Orden recomendado y dependencias

Consultar el [orden de trabajo actualizado](https://github.com/users/lvcas21/projects/1/views/4), con numeración y dependencias nativas entre issues. El estado actual se mantiene en el tablero y en el issue principal.

| Orden | Entrega | Tareas | Condición de salida |
| --- | --- | --- | --- |
| 0 | Preparar el flujo de PRs y acordar el canal de actualización | D1, U0 y revisión de este documento | Flujo verificado, alcance aprobado y decisión de distribución registrada. |
| 1 | Base Rust/Tauri limpia | C1 | Sin dependencias activas de Node/Electron antiguos; aplicación y empaquetado funcionando. |
| 2 | Proyectos persistentes | P1, P2 | Crear y alternar proyectos sin perder cambios, incluso después de reiniciar. |
| 3 | Edición de tiempos y diseño de subtítulos | T1, F1, F2 | Bordes editables y catálogo tipográfico validado en MP4. T1 y las fuentes pueden desarrollarse por separado después de sus dependencias. |
| 4 | Actualización desde la aplicación | U1, U2 | Descarga e instalación verificadas entre dos versiones de prueba, con los proyectos conservados. |
| 5 | Integración y entrega | Q1 | Instalador probado y aprobado para publicar. |

Las entregas son una propuesta de secuencia, no fechas ni números de versión comprometidos. La persistencia de proyectos precede a la instalación de actualizaciones para poder guardar y recuperar el trabajo de forma fiable.

## D1 — Ramas por issue, PRs y revisión gratuita

Este apartado documenta el plan original de 1.5.0. El flujo vigente de revisión
y los checks obligatorios se describen en [CONTRIBUTING.md](CONTRIBUTING.md).

Dependencias: ninguna. Configuración autorizada por el propietario. [Issue #12](https://github.com/lvcas21/Subtexto/issues/12).

- Una rama al comenzar cada issue; PR hacia `main` y enlace `Closes #numero`.
- CI obligatorio con formato, Clippy, tests del núcleo, tests del editor y compilación Windows/Tauri.
- CodeRabbit configurado en español para PRs listas; revisiones gratuitas mientras se cumplan las condiciones de repositorios públicos del proveedor.
- PR y conversaciones resueltas antes de integrar a `main`; squash y eliminación de ramas integradas. Sin auto-merge ni autoaprobación de IA.
- Guía [CONTRIBUTING.md](CONTRIBUTING.md) y plantilla de PR. No exigir una aprobación humana ajena mientras haya un único mantenedor.

**Aceptación:** primera PR con checks aprobados, reglas de `main` verificadas y revisión real de CodeRabbit. La autorización interactiva de la GitHub App corresponde al propietario; el YAML no instala el servicio. La configuración permanece en revisión hasta completar esos pasos.

## C1 — Retirar el código antiguo y ordenar los recursos

Estado actual: integrado en la [PR #14](https://github.com/lvcas21/Subtexto/pull/14). Interfaz en `ui/`, runtime en `resources/runtime/`, backend Node/Electron retirado. La distribución Electron local se archiva en `.tools/legacy-electron`, ignorada por Git.

Dependencias: ninguna. Prioridad: alta.

- Inventariar archivos realmente utilizados por Rust/Tauri, scripts, tests, instalador y licencias.
- Trasladar la interfaz activa de `resources/app/public` a `ui/` y el runtime de medios a `resources/runtime/`, o rutas equivalentes acordadas antes del cambio.
- Actualizar `include_dir!`, resolución de FFmpeg/Whisper, `frontendDist`, recursos del bundle, iconos, fixtures, scripts y documentación.
- Eliminar el servidor Node, sus librerías duplicadas, el arranque Electron, el `package.json` antiguo y el comando `legacy`.
- Retirar de la carpeta de trabajo los ejecutables, DLL, paquetes y locales del antiguo Electron que ya no se usan. No borrar videos del usuario, proyectos, modelos, herramientas actuales ni artefactos de versiones nuevas.
- Revisar `LICENSE`, `LEEME.md` y `TERCEROS.txt`: el `LICENSE` recibido corresponde a Electron; no presentarlo como licencia del código propio. Conservar todas las atribuciones de componentes que sigan distribuyéndose.
- Mantener la referencia histórica en Git y en la etiqueta `v1.4.0`.

**Aceptación:** compilación, pruebas y creación del instalador con las rutas nuevas; ausencia de referencias ejecutables a Electron o al servidor Node antiguo; FFmpeg y Whisper incluidos y operativos. HTML/CSS/JS de la interfaz y scripts de desarrollo/pruebas `.cjs` se conservan cuando tienen uso actual: no son el backend obsoleto.

## P1 — Guardado y migración de proyectos en Rust

Completado en PR #17. Documentación de
formatos, migración y recuperación en [docs/PROJECTS.md](docs/PROJECTS.md).

Dependencias: C1. Prioridad: alta.

- Definir un manifiesto versionado por proyecto: ID, nombre, video, subtítulos y palabras, estilo, idioma, fechas, posición del reproductor y revisiones de medios.
- Usar las carpetas y UUID existentes como base. Propuesta inicial: manifiestos JSON con escritura atómica y catálogo reconstruible; evaluar SQLite solo si aparecen necesidades que lo justifiquen.
- Llevar el autoguardado a Rust; el navegador puede conservar preferencias de interfaz, pero deja de ser el único lugar donde existe el texto editado.
- Incorporar cambios de esquema y copia de respaldo antes de migrar.
- Importar videos y metadatos existentes y recuperar el borrador disponible en `subtexto-project-v1`. No prometer recuperar correcciones anteriores que nunca se guardaron en disco ni permanecen en ese borrador.
- Mantener la eliminación de silencios como una revisión reversible del video del mismo proyecto, evitando llenar la biblioteca con variantes técnicas. Migrar las relaciones `original` ya existentes.
- Aislar guardados y trabajos por ID: una respuesta tardía de transcripción/exportación no puede reemplazar el proyecto que el usuario acaba de abrir.

**Aceptación:** guardar A, abrir B, reiniciar y recuperar ambos sin mezclar video, textos, palabras o estilos; migración repetible sin duplicados; recuperación ante escritura fallida; restauración del original tras cortar silencios y reiniciar.

## P2 — Biblioteca y creación de proyectos

Dependencias: P1. Prioridad: alta.

- Pantalla **Proyectos** con nombre, miniatura, fecha de modificación, duración y acceso al proyecto reciente.
- Acciones: crear proyecto vacío, importar su video, abrir, renombrar, duplicar y archivar/eliminar con confirmación.
- Un video por proyecto. Cambiar el video debe ser una acción explícita con tratamiento de los subtítulos existentes; importar otro trabajo puede crear otro proyecto.
- Guardar antes de cambiar de proyecto y mostrar estado de guardado. Resolver errores de guardado antes de abandonar el editor.
- Permitir cambiar de proyecto mientras una tarea continúa, mostrando a qué proyecto pertenece; bloquear operaciones incompatibles sobre el mismo video.
- Informar de medios no disponibles y permitir volver a vincularlos cuando corresponda. Eliminar un proyecto no borra silenciosamente un archivo externo del usuario ni recursos compartidos con otro proyecto.

**Aceptación:** tres proyectos con videos distintos, alternancia y reapertura tras reinicio; duplicados independientes; archivo/eliminación sin afectar los demás; tareas y progreso asociados al proyecto correcto.

## T1 — Recortar subtítulos arrastrando sus bordes

Dependencias: P1. Prioridad: alta.

- Añadir tiradores izquierdo/derecho al subtítulo seleccionado, con cursor, foco y área de interacción usable incluso en bloques cortos.
- Tirador izquierdo cambia únicamente el inicio; derecho únicamente el final. Arrastrar el centro sigue moviendo el subtítulo completo.
- Mostrar los tiempos durante el gesto, respetar zoom y desplazamiento horizontal, y mantener la vista previa sincronizada.
- Respetar límites del video y duración mínima de 50 ms, o un fotograma si es mayor. No modificar los subtítulos vecinos para resolver cruces sin una acción explícita del usuario.
- Registrar una sola entrada de deshacer por gesto; cancelar el puntero restaura el estado previo.
- Dar soporte a mouse, interacción táctil/puntero y ajuste por teclado.

**Regla de palabras:** recortar la ventana de un subtítulo no acelera ni ralentiza la voz. Conservar los tiempos originales de las palabras para poder volver a extender el borde; limitar su visualización/exportación a la ventana activa. Mover todo el bloque traslada sus tiempos. Revisar el modelo/validadores actuales, porque `retimeCaption()` hoy reescala tiempos al modificar la duración. Aplicar una regla coherente también a los campos numéricos.

**Aceptación:** ambos bordes funcionan en varios niveles de zoom, con scroll y al lado de los extremos del video; ningún gesto mueve por accidente todo el bloque; guardado, deshacer/rehacer y exportación conservan el resultado; el modo por palabra/resaltado no pierde su sincronización con la voz.

## F1 — Catálogo de fuentes incluido en la aplicación

Dependencias: C1. Prioridad: alta.

La mejora busca una identidad visual para video, además de ampliar la lista de fuentes del sistema.

- Preparar una selección inicial de 8–12 familias con estilos contrastantes: titulares condensados, sans geométricas, opciones redondeadas y lectura editorial.
- Candidatas para comparar: **Anton, Bebas Neue, Oswald, Montserrat, Poppins y Barlow Condensed**, junto con Inter/Manrope cuando aporten variedad. La selección definitiva dependerá de las muestras, compatibilidad y licencia de cada archivo.
- Incluir archivos y pesos necesarios en la distribución; funcionamiento sin conexión y sin pedir que el cliente instale fuentes.
- Usar un catálogo compartido entre Rust y la interfaz. Cargar las fuentes en la vista previa y suministrarlas explícitamente a FFmpeg/libass para exportar.
- Verificar tildes, ñ, puntuación, pesos reales y salto de línea; preferir formatos/pesos que ambas rutas rendericen de forma consistente.
- Incluir las licencias y atribuciones correspondientes. Mantener compatibles las fuentes y estilos de proyectos anteriores.

**Aceptación:** mismo diseño en un Windows sin esas fuentes instaladas; exportación coherente con la vista previa; fuentes disponibles sin Internet; pruebas con texto español y todos los modos de subtítulos.

## F2 — Selector visual y estilos de subtítulos

Dependencias: F1. Prioridad: media-alta.

- Selector con muestra del nombre y del texto del usuario, agrupado por estilo visual.
- Proponer una primera colección breve de diseños: titular condensado, podcast legible, red social contundente y minimalista.
- Combinar familia/peso con las opciones de fondo y resaltado existentes. Mantener independientes el modo de aparición, el texto, los tiempos y la posición.
- Preparar muestras comparables sobre el mismo video para revisar la propuesta visual con el usuario antes de cerrar el catálogo.

**Aceptación:** se percibe una diferencia clara frente a la colección actual; selección y cambios persistentes por proyecto; ningún diseño desplaza los subtítulos ni altera los tiempos; resultado validado en MP4 y video vertical. SRT seguirá conteniendo texto y tiempos.

## U0 — Distribución mediante GitHub Releases

Estado: completado. El propietario confirmó GitHub Releases de lvcas21/Subtexto como canal. Instaladores, manifiesto y firmas se publicarán como assets de los releases estables al implementar U1. No se requieren credenciales del desarrollador en el EXE.

[Issue #8 cerrado](https://github.com/lvcas21/Subtexto/issues/8). U1 conserva sus dependencias C1 y P1.

## U1 — Actualizador Rust y publicación de artefactos firmados

Dependencias: C1, P1, U0. Prioridad: alta.

- Integrar el plugin oficial de actualización de Tauri en el escritorio Rust y el manifiesto compatible con el canal elegido.
- Preparar firma de actualizaciones, clave pública en la aplicación y clave privada custodiada para la publicación. Usar el mecanismo oficial; no crear un verificador propio ni desactivar la verificación.
- Ampliar la publicación con instalador, firma y manifiesto de actualización, conservando la descarga manual y SHA-256.
- Elegir versiones por SemVer y arquitectura Windows x64; no instalar una versión igual, anterior o de otro canal sin una política expresa.
- Definir un puente limitado para la interfaz servida actualmente desde `127.0.0.1:41631`. El actualizador residirá en Rust/Tauri; no se expondrá un endpoint que acepte URLs o ejecutables arbitrarios.
- Conservar esquema de proyectos, recursos y revisiones durante la actualización.

**Aceptación:** actualizar una instalación real de prueba a una versión posterior; rechazar artefactos con firma inválida; conservar proyectos y ajustes; comprobar descarga interrumpida, error de red y arquitectura incorrecta.

**Primera instalación:** la versión 1.4.0 todavía no contiene un actualizador. La primera versión que lo incorpore deberá instalarse manualmente; las siguientes podrán llegar mediante el nuevo flujo.

## U2 — Revisar actualizaciones, aviso superior e instalación

Dependencias: U1, P2. Prioridad: alta.

- Botón **Revisar actualizaciones**, con versión instalada y resultado de la comprobación.
- Comprobación automática no bloqueante al iniciar; propuesta de volver a comprobar cada 24 horas mientras la app permanezca abierta.
- Barra superior cuando exista una nueva versión: versión disponible, notas breves, posponer e instalar.
- Progreso de descarga, estados claros y posibilidad de reintentar. La falta de Internet no interrumpe la edición local.
- Antes de instalar: guardar todos los proyectos y resolver transcripciones, exportaciones o cortes activos. No cerrar la aplicación silenciosamente durante un trabajo.
- Confirmar la instalación/reinicio y reabrir el proyecto que estaba activo.

**Aceptación:** casos «al día», «nueva versión», «sin conexión», «error» e «instalando»; barra usable en ventanas pequeñas; comprobaciones sin mensajes repetitivos; ningún guardado perdido ni trabajo terminado por sorpresa.

## Q1 — Pruebas de integración y entrega

Dependencias: C1, P1, P2, T1, F1, F2, U1, U2.

- Pruebas Rust de persistencia, migración, permisos de operaciones, tiempos y validación de fuentes.
- Pruebas de interfaz: biblioteca, cambios de proyecto, bordes con zoom/scroll, teclado, guardado y estados de actualización.
- Pruebas reales con FFmpeg/Whisper: subtítulos por palabra, resaltado, estilos y eliminación/restauración de silencios.
- Comparaciones visuales de vista previa y MP4 con las fuentes incluidas.
- Probar instalador en una cuenta/equipo limpio y actualización entre dos versiones instaladas, además del modo de desarrollo.
- Revisar licencias y avisos de los componentes efectivamente distribuidos después de la limpieza.
- Documentar cambios y migración; publicar únicamente después de validar y aprobar la entrega.

**Aceptación:** verificación completa, plan de recuperación comprobado, proyecto de 1.4.0 migrado sin perder los cambios disponibles y repositorio con documentación consistente. El trabajo del cliente no se utiliza como fixture sin autorización.

## Kanban propuesto

Límite recomendado: una tarea de implementación en curso por responsable. Para pasar a revisión deben estar enlazados los cambios y sus pruebas. «Hecho» requiere cumplir la aceptación y actualizar este roadmap.

| Por definir / bloqueado | Backlog | En curso | En revisión | Hecho |
| --- | --- | --- | --- | --- |
| — | P1, P2, T1, F1, F2, U1, U2, Q1 | — | C1: limpieza (PR #14) | D1, U0 |

### Estado de GitHub Projects

Acceso verificado y tablero creado: [**Subtexto — Roadmap: Kanban**](https://github.com/users/lvcas21/projects/1/views/3).

- Project vinculado a `lvcas21/Subtexto`, inicialmente privado y actualmente **público**.
- Vista Board con columnas según el campo Status: Por definir / bloqueado, Backlog, En curso, En revisión y Hecho.
- Doce tarjetas: el issue principal y sus once subtareas, incluida D1. D1 y U0 completados. C1 en curso o revisión según su PR.
- Las funciones de la aplicación no se han comenzado ni marcado como hechas. No se guardan tokens en el repositorio.

## Decisiones y fuentes de referencia

- Confirmado por el usuario: varios proyectos independientes, **un video por proyecto**.
- Confirmado: GitHub Releases como canal de distribución para clientes.
- Pendiente para implementación: aprobación visual de la selección de fuentes y diseños, usando muestras comparables.
- Completado: acceso a GitHub Projects, tablero y tarjetas con sus estados iniciales. El tablero es actualmente público.
- [Actualizador oficial de Tauri: firmas, endpoints y artefactos](https://v2.tauri.app/plugin/updater/).
- [GitHub Projects: API y permisos](https://docs.github.com/en/issues/planning-and-tracking-with-projects/automating-your-project/using-the-api-to-manage-projects).
- [Bebas Neue: metadatos y licencia de la familia](https://github.com/google/fonts/blob/main/ofl/bebasneue/METADATA.pb).
- [Barlow Condensed: metadatos de la familia](https://github.com/google/fonts/blob/main/ofl/barlowcondensed/METADATA.pb) y [licencia](https://github.com/google/fonts/blob/main/ofl/barlowcondensed/OFL.txt).

## Seguimiento en GitHub

[Issue principal del roadmap](https://github.com/lvcas21/Subtexto/issues/1), con las once tareas asociadas como subtareas:

| Tarea | Issue | Estado inicial |
| --- | --- | --- |
| D1 — Flujo de PRs y revisión gratuita | [#12](https://github.com/lvcas21/Subtexto/issues/12) | En revisión |
| C1 — Limpieza y recursos | [#2](https://github.com/lvcas21/Subtexto/issues/2) | Backlog |
| P1 — Persistencia y migración | [#3](https://github.com/lvcas21/Subtexto/issues/3) | Backlog |
| P2 — Biblioteca de proyectos | [#4](https://github.com/lvcas21/Subtexto/issues/4) | Backlog |
| T1 — Bordes en la línea de tiempo | [#5](https://github.com/lvcas21/Subtexto/issues/5) | Backlog |
| F1 — Fuentes incluidas | [#6](https://github.com/lvcas21/Subtexto/issues/6) | Backlog |
| F2 — Selector visual y diseños | [#7](https://github.com/lvcas21/Subtexto/issues/7) | Backlog |
| U0 — Canal de actualizaciones | [#8](https://github.com/lvcas21/Subtexto/issues/8) | Por definir / bloqueado |
| U1 — Actualizador y firmas | [#9](https://github.com/lvcas21/Subtexto/issues/9) | Backlog |
| U2 — Aviso e instalación | [#10](https://github.com/lvcas21/Subtexto/issues/10) | Backlog |
| Q1 — Integración y entrega | [#11](https://github.com/lvcas21/Subtexto/issues/11) | Backlog |

Los estados iniciales de esta tabla están reflejados en el [tablero de la versión 1.5, actualmente público](https://github.com/users/lvcas21/projects/1/views/3). El tablero contiene el estado actualizado de esa entrega.
