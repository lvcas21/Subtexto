# Publicar una versión de Subtexto

Main integra tareas que pasaron revisión y CI. Un merge no publica una versión ni
cambia lo que descargan los usuarios. GitHub Releases asocia cada versión a una
etiqueta de Git y a un commit concreto.

## Preparar una entrega

1. Agrupar los issues de la versión y comprobar sus criterios de aceptación.
2. Integrar sus PRs mediante squash, con los cuatro checks obligatorios aprobados.
3. Preparar una PR con notas y el mismo número de versión en package.json,
   crates/subtexto-core/Cargo.toml, src-tauri/Cargo.toml y src-tauri/tauri.conf.json.
   Actualizar Cargo.lock con Cargo cuando cambien las versiones de los paquetes.
4. Generar atribuciones e instalador siguiendo README.md, con el runtime, modelo
   y licencias que se distribuirán a los clientes.
5. Probar ese instalador en Windows, el arranque, recursos incluidos, importación,
   transcripción Whisper, MP4/SRT, silencios y conservación de datos existentes.
6. Publicar instalador validado, notas y checksum en un release del commit probado.
   Una reconstrucción diferente requiere volver a verificar el binario resultante.

Si el commit validado y el de integración por squash tienen el mismo árbol de Git,
se puede reutilizar el instalador exacto de la ejecución aprobada. Verificar el
digest del artefacto de Actions y sus SHA256SUMS, conservar validation-report.json
y registrar ambos commits y el árbol idéntico en release-provenance.json. La etiqueta
apunta al commit integrado. No es necesario reconstruir únicamente por el squash;
un binario reconstruido sí requiere validar de nuevo ese binario.

Las correcciones compatibles pueden publicarse como 1.5.1 y las funciones nuevas
compatibles como 1.6.0. Los cambios incompatibles requieren evaluar una versión mayor.
Estos números son ejemplos y no comprometen versiones concretas para el roadmap.

## Candidatas y estabilización

Para una prueba previa con usuarios, publicar una prerelease como v1.6.0-rc.1 con
un instalador identificado con esa versión. Preparar después la versión estable
con sus metadatos definitivos y verificar su instalador.

Se puede crear temporalmente release/1.6 para corregir una candidata mientras avanza
otro desarrollo en main. Las correcciones deben quedar también integradas en main.
No mantenemos una rama pre-prod permanente.

## Límites actuales de la automatización

CI comprueba formato, Clippy, tests Rust y JavaScript, compilación Windows,
regresiones de navegador/FFmpeg y el puente nativo de Tauri/WebView2. Los pushes y
PRs no publican releases. El workflow manual de candidato firmado crea solamente
un borrador con sus artefactos, después de validar fuentes, medios y Whisper.

Los releases preparados con ese workflow incluyen manifiesto, firma vinculada a
la versión y checksums. Las prereleases quedan fuera del canal estable. Consulta
[firma, custodia y pruebas del actualizador](docs/UPDATES.md). Publicar el borrador
requiere verificar el instalador y la actualización real contemplada en Q1.
