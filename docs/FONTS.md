# Fuentes de subtítulos

La aplicación incluye ocho familias adicionales, sin descargas durante la edición:

| Familia | Peso incluido | Uso visual |
| --- | --- | --- |
| Anton | 400 | Titulares compactos |
| Bebas Neue | 400 | Titulares altos y estrechos |
| Barlow Condensed | 700 | Frases largas en poco espacio |
| Poppins | 700 | Texto geométrico y redondeado |
| Archivo Black | 400 | Titulares gruesos |
| Lilita One | 400 | Texto redondeado y expresivo |
| Alfa Slab One | 400 | Titulares con remates gruesos |
| Patua One | 400 | Texto con remates suaves |

Se conservan las seis opciones anteriores y sus identificadores para abrir proyectos
antiguos. Las fuentes antiguas usan las instaladas en el sistema; las ocho nuevas
utilizan archivos incluidos. El estilo de proyectos existentes no cambia.

El catálogo compartido está en `ui/assets/fonts/catalog.json`. Registra archivo,
familia, peso, procedencia con revisión fija y SHA-256. Los archivos TTF permanecen
sin modificar y cada familia conserva su licencia SIL OFL 1.1. Procedencia:
[Google Fonts, revisión d50d12f](https://github.com/google/fonts/tree/d50d12f162efc7bde4ce60f64b03949c56c9f317/ofl).

La vista previa carga los TTF locales mediante `fonts.css`. Rust incrusta esos mismos
archivos y extrae la fuente seleccionada dentro del trabajo de exportación;
FFmpeg/libass la carga mediante `fontsdir=fonts`. Los pesos 400 se exportan sin negrita
sintética y los 700 con el peso correspondiente. No se instalan fuentes globalmente.
El instalador incluye también archivos y licencias en `licenses/subtitle-fonts`.

Los tests comprueban hashes, licencias, peso TrueType y caracteres españoles.
La prueba de navegador carga cada familia y exporta un MP4 real con ella, verifica
que recibió el mismo TTF y que las ocho familias producen imágenes distintas.

## Selector y diseños

La galería agrupa las familias por Lectura, Titulares, Expresivas y Sistema.
Permite buscar por nombre y comparar un texto editable sobre el mismo fotograma
del video activo. Ese texto de muestra no modifica los subtítulos.

La preferencia confirmada es priorizar estilos sobrios y legibles. La primera fila
destaca Poppins, Barlow Condensed y Patua One. Los cuatro diseños son Compacto,
Lectura con fondo, Editorial y Lectura limpia. Cambian únicamente familia, tamaño
y fondo; conservan el modo de aparición, el resaltado elegido, la posición y todos
los textos y tiempos. Admiten deshacer/rehacer y guardado por proyecto.

Las muestras comparables se generan en `test-output/editor-*/font-comparison.png`.
