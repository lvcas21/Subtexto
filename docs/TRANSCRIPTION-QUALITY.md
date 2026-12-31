# Evaluación de subtítulos automáticos

La [tarea #27](https://github.com/lvcas21/Subtexto/issues/27) busca reducir las
correcciones de texto y de sincronización. Esta primera medición caracteriza el
reconocedor de 1.5.0 y permite comparar salidas con el mismo analizador de Rust
que usa Subtexto.

## Línea base inicial

Se usó el clip incluido en `ui/assets/demo.mp4`, con voz de FLEURS `es_419`, ID
1775. La atribución está en [TERCEROS.txt](../TERCEROS.txt). La referencia textual
se tomó de `demo.json`. Sus tiempos son de edición y no tienen marcas por palabra,
así que no se usaron como referencia temporal.

| Configuración, seis hilos CPU | WER | CER | Palabras con tiempos en el analizador 1.5.0 | Tiempo de Whisper |
| --- | ---: | ---: | ---: | ---: |
| `base-q5_1`, configuración de 1.5.0 | 20,0 % | 4,8 % | 32 de 32 | 26,3 s |
| `base-q5_1`, más `-dtw base` | 20,0 % | 4,8 % | 32 de 32 | 24,6 s |
| `base-q5_1`, más `-nfa -dtw base` | 20,0 % | 4,8 % | 32 de 32 | 10,3 s |
| `small-q5_1`, misma configuración de 1.5.0 | 23,3 % | 5,3 % | 24 de 32 | 98,2 s |

Una ejecución por configuración, archivo de 17 s. El binario desactiva DTW con
flash attention. Con `-nfa -dtw base` sí emitió marcas `t_dtw`. Subtexto todavía
lee los offsets convencionales. Hace falta medir las marcas DTW frente a una
referencia temporal antes de adoptar ese modo. `small` aumentó el tamaño del
archivo de 59,7 MB a 190,1 MB y empeoró el texto de esta muestra. Estos datos no
justifican sustituir `base`. Una ejecución por variante tampoco basta para una
comparación general de velocidad.

### Corrección de marcas de duración cero

En la salida de `small`, dos palabras tenían inicio y fin idénticos. El analizador
de 1.5.0 descartaba por eso los tiempos de las ocho palabras de la frase. Con el
cambio, reserva hasta 10 ms para cada palabra afectada si hay espacio entre
vecinas, y conserva las demás marcas. La misma salida pasa de 24 a 32 palabras
con tiempos válidos. El texto y los tiempos que ya eran válidos dan el mismo
resultado. Esto mejora la cobertura de sincronización. Los 10 ms son una
estimación mínima y no una medición de cuánto duró la palabra.

Un caso visible en la línea base es «milisegundos», que aparece como «milésimos
segundos». La segunda palabra queda activa de 12,04 a 15,00 s. Esa duración se
observó en la salida, pero aún no tenemos una medición acústica de su error.

## Base y Turbo desde Subtexto

Medición de la [tarea #38](https://github.com/lvcas21/Subtexto/issues/38), del 31 de
diciembre de 2026. Se transcribió mediante la API, con el `whisper-cli.exe` que se
distribuye, sus argumentos habituales y español explícito. Solo cambia `-m`.

| Muestra | Modelo | WER | CER | Palabras con tiempos | Tiempo | Por minuto de audio | Pico de RAM |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Demo FLEURS, 17,0 s | Base | 20,0 % | 4,8 % | 32 de 32 | 22,2 s | 78 s | 227 MB |
| Demo FLEURS, 17,0 s | Turbo | 10,0 % | 3,7 % | 31 de 31 | 185,8 s | 657 s | 852 MB |
| MLS español, 10,5 s | Base | 15,0 % | 1,9 % | 21 de 21 | 24,4 s | 139 s | 223 MB |
| MLS español, 10,5 s | Turbo | 5,0 % | 1,0 % | 20 de 20 | 181,8 s | 1040 s | 828 MB |

Equipo: Intel Core i5-9400F, 6 núcleos, 16 GB, Windows 11, sin usar la gráfica y con
cinco hilos. El tiempo incluye cargar el modelo. La RAM es el pico del conjunto de
trabajo de `whisper-cli`; la memoria reservada llegó a 740 MB con Base y a 1,37 GB con
Turbo. La muestra MLS es la fila 7 de `spanish/test` de
[Multilingual LibriSpeech](https://huggingface.co/datasets/facebook/multilingual_librispeech)
(ID `11266_10604_000007`), CC BY 4.0, y no se incluye en el repositorio.

Con idioma automático, Turbo dio el mismo texto en la muestra MLS, pero tardó 360,4 s y
usó el doble de procesador: detectar el idioma exige analizar el audio una vez más.
Indicar el idioma ahorra ese tiempo.

Límites de estos datos:

- Son dos muestras cortas de habla leída, con 30 y 20 palabras: una sola palabra mueve
  el WER 3 o 5 puntos. Turbo cometió menos errores en ambas, lo que no asegura el mismo
  resultado con otras voces, ruido o acentos.
- Hay una ejecución por combinación y el equipo estaba en uso. La misma muestra tardó
  entre 186 y 242 s con Turbo en dos intentos.
- Whisper procesa ventanas de 30 segundos, así que un clip corto cuesta casi lo mismo que
  medio minuto y el valor por minuto queda inflado. No se midieron videos largos.
- La cobertura indica cuántas palabras tienen tiempos, no si son exactos.

### Codificación del archivo de Whisper

`whisper-cli` 1.8.3 copia en su JSON la ruta de `-m` con la codificación de Windows. Si
la carpeta del modelo tiene un acento, por ejemplo en el nombre del usuario, el archivo
deja de ser UTF-8 válido y la transcripción se pierde al final, con cualquier modelo. Por
eso Subtexto ejecuta Whisper desde esa carpeta y solo le pasa el nombre del archivo.

El vocabulario de Turbo tiene 1476 tokens que contienen solo parte de una letra. Una letra
se puede repartir entonces entre dos tokens, o entre dos frases si el modelo pone una
marca de tiempo en medio. El corte por longitud no la parte, porque con `-sow` solo se
hace antes de un espacio. Subtexto completa esas letras y conserva sus tiempos; si una
frase termina en mitad de una letra, la une con la siguiente. No se observó en las
muestras de esta página. Cualquier otro byte no válido se trata como un archivo dañado.

## Parakeet desde Subtexto

Medición de la [tarea #37](https://github.com/lvcas21/Subtexto/issues/37), del 31 de
diciembre de 2026, en el mismo equipo y también mediante la API. Se usó el motor MT 2.0.4 que
se descarga, con cuatro hilos e idioma automático. Los datos de Base y Turbo son los de la
tabla anterior.

| Muestra | Modelo | WER | CER | Sust. / omis. / inserc. | Palabras con tiempos | Tiempo | Pico de RAM |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Demo FLEURS, 17,0 s | Base | 20,0 % | 4,8 % | – | 32 de 32 | 22,2 s | 227 MB |
| Demo FLEURS, 17,0 s | Turbo | 10,0 % | 3,7 % | – | 31 de 31 | 185,8 s | 852 MB |
| Demo FLEURS, 17,0 s | Parakeet | 6,7 % | 1,6 % | 1 / 0 / 1 | 31 de 31 | 3,7 s | 916 MB |
| MLS español, 10,5 s | Base | 15,0 % | 1,9 % | – | 21 de 21 | 24,4 s | 223 MB |
| MLS español, 10,5 s | Turbo | 5,0 % | 1,0 % | – | 20 de 20 | 181,8 s | 828 MB |
| MLS español, 10,5 s | Parakeet | 10,0 % | 1,9 % | 2 / 0 / 0 | 20 de 20 | 3,3 s | 852 MB |

El tiempo no incluye la comprobación del modelo en el primer uso de cada ejecución. La
memoria reservada llegó a 931 MB en estas muestras.

### Videos largos

| Muestra | WER | CER | Sust. / omis. / inserc. | Palabras de la referencia | Tiempo | Pico de RAM |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| MLS, lector A, 9 min 56 s | 3,3 % | 1,0 % | 36 / 3 / 0 | 1187 | 76,6 s | 1,37 GB |
| MLS, lector B, 4 min 1 s | 8,1 % | 3,7 % | 37 / 13 / 4 | 663 | 37,9 s | 1,38 GB |
| MLS, lector C, 4 min 26 s | 4,5 % | 1,5 % | 21 / 3 / 1 | 555 | 35,8 s | 1,37 GB |
| Voz sintética, 1 min 50 s | 1,0 % | 0,8 % | 1 / 2 / 0 | 305 | 14,7 s | 1,38 GB |
| Las dos muestras cortas, repetidas sin pausas, 4 min 8 s | 10,0 % | 3,5 % | 37 / 0 / 10 | 470 | 31,1 s | 1,37 GB |
| La muestra MLS corta, repetida cuatro veces, 42 s | 5,0 % | 1,0 % | 4 / 0 / 0 | 80 | 5,8 s | 1,38 GB |

Los lectores son las filas 0 a 39, 900 a 915 y 1900 a 1915 de `spanish/test` de Multilingual
LibriSpeech, unidas en orden y sin fragmentos repetidos. La voz sintética es un texto propio
leído por la voz Helena de Windows. La memoria reservada llegó a 1,78 GB y no depende de la
duración. Todas las palabras recibieron tiempos, en orden y dentro del video.

La muestra de 4 min 8 s es un caso extremo que alterna dos voces, y sirvió para elegir las
ventanas. Con ventanas de hasta 60 segundos el motor omitió 102 de las 470 palabras, incluidas
frases completas y claras. Con las actuales, de hasta 20 segundos, no omitió ninguna. Las 10
inserciones no son repeticiones de las uniones: ya estaban antes de cambiarlas.

Con el lector B el motor se saltó dos tramos de 13 y 16 segundos de voz clara. Repetir esas
ventanas en dos mitades y rellenar con ellas los tramos vacíos redujo las omisiones de 89 a 13
de 663 palabras, con una inserción y dos sustituciones más. Sigue siendo posible que falte algún fragmento.

### Palabras en el borde de una ventana

Una palabra que solo oyó la ventana que termina se descarta si está en su último medio segundo
y la siguiente escribió otra cosa a menos de 0,3 s. Así puede perderse una palabra real: en
«él vino», si la segunda ventana omite «él», solo queda «vino». Se probó a exigir que ambas se
solaparan, con la misma salida del motor para las ocho muestras de esta página:

| Regla | Errores con los cortes normales | Errores con cortes de 9 a 15 s |
| --- | ---: | ---: |
| Actual | 176 | 173 |
| Exigir solape | 180 | 182 |

Las palabras inventadas no se distinguen de esa por su distancia al borde: algunas terminaban a
0,38 y 0,44 s de él, más lejos que «él» (0,36 s). Se conserva la regla actual.

### Texto espurio, silencio y voz breve

- Veinte segundos de silencio absoluto, un tono, sonidos modulados y 12 grabaciones de ruido
  blanco, rosa y marrón dieron un resultado vacío, igual que un video de un minuto con ruido.
  No se probó con música real ni con voces de fondo.
- De 12 fragmentos de 0,92 s cortados de la muestra MLS, el motor dejó 3 vacíos. Es un límite
  suyo: ocurre con el mismo audio fuera de Subtexto. Al repetirlos con silencio alrededor, los
  tres dieron texto, aunque no siempre exacto («La Suprema Superior.»).
- No se repite un fragmento en el que suena menos de una cuarta parte. De otros 180 de 0,92 s
  cortados de los tres lectores, ocurrió con tres vacíos, dos de ellos casi en silencio. El
  tercero, con 9 de 46 bloques sonoros, dio «Первое» al repetirlo.
- Un fragmento de un segundo con «mansedumbre» dio «Hombre.», y otro de medio segundo con
  «Tú has» dio «Twas». Con una o dos palabras aisladas el motor puede equivocarse de palabra
  y de idioma.

Límites de estos datos:

- Son pocas muestras de habla leída, con 30 y 20 palabras en las cortas. No demuestran una
  exactitud general ni cubren conversaciones, acentos o ruido.
- Hay una ejecución por muestra y el equipo estaba en uso.
- El motor mide en pasos de 80 ms y adelanta las últimas palabras de cada ventana. En la zona
  común, la misma palabra llegó a variar 0,54 s. De cada palabra común se usan los tiempos de
  la ventana que termina si su mitad queda antes del corte, y los de la siguiente si queda
  después. No hay una referencia por palabra con la que medir el error de los tiempos.
- Las cifras expresadas con palabras («veinte») pueden aparecer con números («20») y cuentan
  como error.

## Repetir la medición

En Windows, desde la raíz del repositorio y con el runtime instalado:

```powershell
$out = 'test-output/transcription-baseline'
New-Item -ItemType Directory -Force $out | Out-Null
& resources/runtime/win32-x64/ffmpeg.exe -v error -nostdin -y -i ui/assets/demo.mp4 -map 0:1 -af 'aresample=async=1:first_pts=0' -ac 1 -ar 16000 -c:a pcm_s16le "$out/demo.wav"
& resources/runtime/win32-x64/whisper-cli.exe -m resources/runtime/models/ggml-base-q5_1.bin -l es -ng -t 6 -sow -ml 43 -ojf -of "$out/base" -f "$out/demo.wav"
node scripts/cargo.cjs run -q -p subtexto-core --example inspect_whisper -- "$out/base.json" 16.958333 | Set-Content -Encoding UTF8 "$out/base-captions.json"
@'
const fs = require('node:fs');
const { captions } = require('./ui/assets/demo.json');
const text = captions.map(caption => caption.text).join(' ');
fs.writeFileSync('test-output/transcription-baseline/reference.json', JSON.stringify([{ text }]));
'@ | node
node scripts/score-transcription.cjs "$out/reference.json" "$out/base-captions.json"
```

Para repetir los otros intentos, cambia `-of` y añade `-dtw base`, `-nfa -dtw base` o selecciona el
modelo [`ggml-small-q5_1.bin`](https://huggingface.co/ggerganov/whisper.cpp/blob/main/ggml-small-q5_1.bin)
verificado contra el SHA que publica su distribuidor. El archivo no se incluye en
Git ni en el instalador.

Para repetir la medición de Turbo, instálalo como indica [MODELS.md](MODELS.md) y usa en
`-m` el archivo `ggml-large-v3-turbo-q5_0.bin` de la carpeta `models/turbo-<versión>`.

## Validación para elegir un cambio

Evalúa cada clip con su transcripción de referencia. Usa el esquema de subtítulos
de Subtexto para marcar `start` y `end` en segundos por frase y en `words`. Omite
los tiempos que no estén anotados. El script mide WER y CER con puntuación y
mayúsculas normalizadas, distingue sustituciones, omisiones e inserciones y
reporta mediana y P95 del error absoluto de cada borde. Los tiempos se comparan
en palabras iguales y en frases con los mismos límites de texto. Compara también
el número de muestras y la cobertura de tiempos. Una salida sin tiempos devuelve
mediciones nulas, no un error de cero.

Antes de elegir el motor o los ajustes, queda reunir muestras autorizadas con
referencias temporales revisadas y separar los clips de ajuste y de validación.
Cubrir acentos de español, habla rápida, pausas, ruido y grabaciones largas. Para
puntuar grabaciones largas, cortar las referencias y salidas en ventanas con la
misma base de tiempos. Medir las marcas después de transcribir el archivo entero.
Definir las metas desde la línea base del conjunto de validación y exigir mejora
en texto y en tiempos, sin perder cobertura. Comparar también tiempo de proceso,
memoria, tamaño del instalador y sincronización tras cortar y restaurar silencios.
