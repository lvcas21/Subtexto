# Fuentes de subtítulos

La aplicación incluye 16 familias adicionales, sin descargas durante la edición:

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
| Bangers | 400 | Cómic inclinado, solo mayúsculas |
| Sigmar One | 400 | Titulares extragruesos, solo mayúsculas |
| Russo One | 400 | Tecnología y deportes |
| Pacifico | 400 | Pincel redondeado |
| Caveat Brush | 400 | Rotulador informal |
| Shrikhand | 400 | Retro con curvas |
| Black Ops One | 400 | Acción, estilo militar |
| Press Start 2P | 400 | Videojuego de 8 bits |

Se conservan las seis opciones anteriores y sus identificadores para abrir proyectos
antiguos. Las fuentes antiguas usan las instaladas en el sistema; las 16
adicionales utilizan archivos incluidos. El estilo de proyectos existentes no cambia.

El catálogo compartido está en `ui/assets/fonts/catalog.json`. Registra archivo,
familia, peso, procedencia con revisión fija y SHA-256. Los archivos TTF permanecen
sin modificar y cada familia conserva su licencia SIL OFL 1.1. Procedencia:
[Google Fonts, revisión d50d12f](https://github.com/google/fonts/tree/d50d12f162efc7bde4ce60f64b03949c56c9f317/ofl).

La vista previa carga los TTF locales mediante `fonts.css`. Rust incrusta esos mismos
archivos y extrae la fuente seleccionada dentro del trabajo de exportación;
FFmpeg/libass la carga mediante `fontsdir=fonts`. Los pesos 400 se exportan sin negrita
sintética y los 700 con el peso correspondiente. No se instalan fuentes globalmente.

La vista previa es la referencia y el MP4 se ajusta a ella con todas las fuentes:

- **Tamaño, posición e interlineado.** libass los calcula con las medidas de Windows de
  cada fuente; el navegador usa el cuadratín y un interlineado de 1,1. La copia del
  archivo que recibe cada exportación cambia solo esas dos medidas (`usWinAscent` y
  `usWinDescent` de la tabla `OS/2`) y sus sumas de comprobación. Las letras y el
  archivo original no cambian.
- **Fuentes del sistema.** No se distribuyen. Al exportar se lee el archivo instalado en
  Windows, para todos los usuarios o para el actual. La copia ajustada se borra de la
  carpeta temporal en cuanto termina la exportación. Si la fuente no está instalada se usa Arial, igual que
  la vista previa. Si tampoco está Arial, libass elige la fuente y el tamaño puede variar.
- **Saltos de línea.** El editor mide las líneas que muestra la vista previa y las envía
  con la exportación en `lines`, que no se guarda en el proyecto. Cada línea lleva sus
  caracteres y, si Chrome la dibuja fuera del centro, el desplazamiento en centésimas del
  tamaño de letra: `18 24:-17 9`. También valen para el resaltado, el modo palabra a
  palabra y las palabras más largas que una línea. Si `lines` falta o no corresponde al
  texto, libass reparte las líneas.
- **Fondo.** Usa el mismo margen horizontal y vertical. Las esquinas del MP4 son rectas.

El instalador incluye también archivos y licencias en `licenses/subtitle-fonts`.

Los tests comprueban hashes, licencias, peso TrueType y caracteres españoles.
La prueba de navegador carga cada familia y exporta un MP4 real con ella, verifica
que recibió el mismo TTF, salvo esas medidas y sumas, y que las familias producen imágenes
distintas. `scripts/test-subtitles.cjs` compara una captura de la vista previa con el
MP4, en horizontal y vertical: tamaño, posición, saltos y fondo de cada fuente. Las seis
del sistema solo se comprueban en Windows, porque Linux las sustituye por otras; allí la
prueba lo indica.

## Selector y diseños

La galería agrupa las familias por Lectura, Titulares, Expresivas, Manuscritas,
Temáticas y Sistema.
Permite buscar por nombre y comparar un texto editable sobre el mismo fotograma
del video activo. Ese texto de muestra no modifica los subtítulos.

La primera fila mantiene los estilos sobrios: Poppins, Barlow Condensed y Patua One.
En 1.6 se añaden opciones vistosas elegidas por el propietario después de comparar
muestras. Los diseños sobrios son Compacto, Lectura con fondo, Editorial y Lectura
limpia; los vistosos son Cómic, Urbano, Pincel y Retro. Cambian únicamente familia, tamaño
y fondo; conservan el modo de aparición, el resaltado elegido, la posición y todos
los textos y tiempos. Admiten deshacer/rehacer y guardado por proyecto.

Las muestras comparables se generan en `test-output/editor-*/font-comparison.png`.
