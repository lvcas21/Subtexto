# Version 1.6 de Subtexto

Plan registrado el 27 de diciembre de 2026. Base: **1.5.0**.
Versión objetivo: **1.6**; fecha por definir. Registrar este plan no publica un release
ni inicia la implementación de las funcionalidades.

[Seguimiento principal #26](https://github.com/lvcas21/Subtexto/issues/26) ·
[Milestone 1.6.0](https://github.com/lvcas21/Subtexto/milestone/1) ·
[Kanban](https://github.com/users/lvcas21/projects/2/views/2) ·
[Orden de trabajo](https://github.com/users/lvcas21/projects/2/views/1)

Project público dedicado: **Subtexto — Version 1.6**. El primer Project conserva el roadmap
anterior, sus vistas y sus tarjetas; las tareas #26–#32 pertenecen al nuevo Project.

## Prioridades y orden propuesto

| Orden | Tarea | Resultado esperado | Dependencias |
| --- | --- | --- | --- |
| 1 | [A1 · Precisión de texto y tiempos #27](https://github.com/lvcas21/Subtexto/issues/27) | Menos palabras incorrectas y menos ajustes manuales de sincronización. **Prioridad 1.** | Ninguna |
| 2 | [B1 · Nueva marca #28](https://github.com/lvcas21/Subtexto/issues/28) | Logos suministrados en interfaz, ejecutable e instalador. | Ninguna |
| 3 | [V1 · Vistas y navegación #29](https://github.com/lvcas21/Subtexto/issues/29) | Vista propia de Proyectos y editor separado, sin saturar una única pantalla. | Coordinar con L1 |
| 4 | [L1 · Cargas y progreso #30](https://github.com/lvcas21/Subtexto/issues/30) | Feedback inmediato al importar y estados claros en tareas largas. | Coordinar con V1; importación puede abordarse antes |
| 5 | [F3 · Fuentes vistosas #31](https://github.com/lvcas21/Subtexto/issues/31) | Más personalidad visual, manteniendo legibilidad y catálogo existente. | B1 orienta coherencia visual |
| 6 | [Q2 · Validación y publicación #32](https://github.com/lvcas21/Subtexto/issues/32) | Instalador y actualización desde 1.5.0 comprobados. | A1, B1, V1, L1 y F3 |

Solo A1 tiene prioridad explícita del usuario; el orden del resto es una propuesta.
Las tareas están en Backlog y cada issue incluye su aceptación detallada.

## A1 — Primero, calidad de subtítulos automáticos

Medir el sistema actual con clips propios o autorizados y referencias revisadas:
español, diferentes acentos, voz rápida, pausas, ruido y videos largos. Registrar
errores de palabras (WER/CER), omisiones, repeticiones y desviación temporal por
palabra y frase (mediana y percentil 95). No usar videos de clientes sin permiso.

Revisar modelo/configuración de Whisper, idioma, preparación del audio, offsets y
alineación de palabras. Comparar alternativas locales con la misma muestra y
registrar calidad, tiempo, memoria y tamaño de distribución antes de decidir.
Definir umbrales de aceptación desde la línea base y verificar la mejora en un
conjunto separado. No comprometer un motor, un modelo o cifras sin evidencia.

La aceptación requiere mejoras tanto en el texto como en los tiempos, menos
corrección manual y regresiones de sincronización tras cortes de silencios,
guardado y exportación. Conservar correcciones manuales y funcionamiento local.

## B1 — Logos del usuario

Originales conservados sin modificaciones:

- [Símbolo](../ui/assets/brand/Subtexto_07.svg).
- [Marca horizontal](../ui/assets/brand/Subtexto_07_horizontal.svg).

En esta planificación solo se reubican los originales. La tarea aplicará la marca
en las vistas y generará PNG/ICO para ventana, ejecutable, accesos e instalador.
Comprobar fondos, escalado de Windows, proporciones y tamaños pequeños antes de
retirar los recursos anteriores.

## V1 y L1 — Vistas claras y operaciones visibles

Crear una vista de **Proyectos** propia, separada del **Editor**, con navegación de
ida y vuelta. Conservar búsqueda, miniaturas y acciones de biblioteca; reservar
modales para confirmaciones y acciones acotadas. Revisar el mapa de vistas con el
usuario antes de cerrar el diseño. Miro es una referencia de organización del
espacio, no una integración ni una copia visual.

**Nunca introducir inicio de sesión, cuentas ni autenticación.** La aplicación
continúa siendo local, con un video por proyecto y los proyectos existentes.
Guardar antes de navegar y mantener cada tarea asociada a su proyecto.

Al seleccionar un video, mostrar inmediatamente que se está importando, cubriendo
también copia/subida y análisis antes de que exista un job. Usar porcentajes reales
cuando estén disponibles y actividad por etapas cuando no lo estén. Incluir
estados vacíos, carga, éxito, error, reintento y cancelación cuando sea segura.
Evitar dobles envíos; contemplar teclado, foco, aria-busy/live y movimiento reducido.

## F3 — Más fuentes llamativas

La nueva petición amplía la preferencia anterior por estilos sobrios: añadir
opciones vistosas sin quitar las actuales. Preparar muestras sobre el mismo
video/texto y elegir familias y cantidad con el usuario después de compararlas.
Evaluar variedad real frente a las ocho familias ya incluidas, tildes/ñ, pesos y
licencias redistribuibles. Mantener archivos idénticos en preview y FFmpeg/libass,
funcionamiento sin conexión y atribuciones. Los diseños no alteran texto, tiempos,
posición ni modo de aparición. Validar MP4 horizontal y vertical.

## Q2 — Flujo y salida

Una rama por issue, PR, cuatro checks obligatorios y squash según el flujo vigente.
Main acumula cambios completos; un merge no publica por sí solo una versión.
Antes del release, validar todas las aceptaciones, instalación limpia y actualización
firmada desde 1.5.0 sin perder proyectos ni ediciones. Publicar por GitHub Releases
con instalador, firma, manifiesto, hashes, notas y evidencia.

Esta planificación no cambia el código de la app ni la versión 1.5.0 publicada.
