# Subtexto

El código de la versión Rust/Tauri y sus instrucciones de desarrollo están en [README.md](README.md). Las instrucciones siguientes corresponden a la distribución original de Electron incluida en esta carpeta.

Subtexto abre un video, reconoce la voz con Whisper y muestra cada frase completa en blanco, sincronizada con el audio. Puedes corregir el texto, editar el inicio y fin de cada frase o moverla en la línea de tiempo. Exporta un MP4 con el texto integrado o un SRT con los tiempos.

## Windows 10 y 11 de 64 bits

1. Extrae todo el ZIP en una carpeta.
2. Abre **Subtexto.exe** dentro de la carpeta extraída.
3. Selecciona **Importar video**, elige el idioma y pulsa **Generar subtítulos**.
4. Revisa el resultado y pulsa **Exportar**.

El paquete incluye el modelo Whisper multilingüe y FFmpeg. El procesamiento en la app de escritorio se hace en tu PC y puede funcionar sin Internet. El ejemplo incluido combina una imagen ilustrativa con una grabación abierta en español. El reconocimiento puede confundir palabras, especialmente con ruido o varias voces a la vez.

## Código fuente

El editor está implementado en HTML, CSS y JavaScript. Node.js sirve la interfaz y ejecuta FFmpeg y Whisper. Electron empaqueta la misma interfaz para Windows.

Para ejecutar el proyecto en Linux, necesitas Node.js 22 o posterior y FFmpeg con libass y libx264. Coloca whisper-cli en `runtime/linux-x64` y el modelo `ggml-base-q5_1.bin` en `runtime/models`. También puedes configurar el ejecutable y modelo mediante `SUBTEXTO_WHISPER` y `SUBTEXTO_MODEL`.

Ejecuta `npm start` y abre `http://127.0.0.1:3000/` en ese equipo. En escritorio, los archivos de trabajo se guardan en el directorio de datos de Subtexto.

[Atribuciones y licencias](TERCEROS.txt)
