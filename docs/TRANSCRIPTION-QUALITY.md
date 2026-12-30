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
