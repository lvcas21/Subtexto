# Próxima versión

- Elige el modelo de transcripción de cada proyecto: Whisper Base, incluido; Parakeet, más
  rápido; o Whisper Large v3 Turbo, de mayor capacidad y muy lento en la mayoría de los equipos.
- Parakeet y Turbo se descargan desde el editor, sin cuenta, y después funcionan sin
  conexión. Se puede cancelar la descarga, reintentarla y retirar el modelo.
- Los proyectos existentes siguen con Whisper Base y sus subtítulos no cambian.
- El MP4 muestra los subtítulos con el mismo tamaño, posición, interlineado, saltos de
  línea y margen del fondo que la vista previa, con todas las fuentes.
- **Proyectos existentes:** al volver a exportarlos, el texto saldrá con el tamaño que
  muestra la vista previa, normalmente mayor que en los MP4 anteriores. El texto, los
  tiempos y el estilo guardados no cambian. Los videos ya exportados tampoco.
- La transcripción ya no falla cuando Subtexto o sus modelos están en una carpeta con acentos.
- Una frase que mezcla acotaciones y habla, como «[Música] cantó [Aplausos]», ya no se descarta.
- Con el mismo proyecto abierto en dos ventanas, una ya no borra la transcripción pendiente
  que dejó la otra.

# Subtexto 1.5.0

- Biblioteca para crear, abrir, renombrar, duplicar, archivar y restaurar proyectos.
  Cada proyecto conserva su propio video, subtítulos y estilo.
- Guardado en disco con respaldos y recuperación del borrador de la versión anterior.
- Recorte de subtítulos desde ambos bordes de la línea de tiempo, también con teclado,
  sin perder los tiempos originales de las palabras.
- Ocho fuentes incluidas, galería con texto propio y diseños sobrios de lectura.
- Botón Revisar actualizaciones, aviso superior, progreso de descarga e instalación
  firmada después de guardar y confirmar el reinicio.
- Limpieza del backend antiguo de Node/Electron y más pruebas automáticas de Windows,
  navegador, video, proyectos y actualización.

Si usas la versión 1.4.0, descarga y ejecuta el instalador de esta versión para
incorporar el actualizador. Las siguientes versiones podrán instalarse desde la app.
El instalador conserva los datos existentes; los proyectos archivados o enviados a
la papelera se pueden restaurar desde Proyectos.

La descarga para Windows x64 es `Subtexto_1.5.0_x64-setup.exe`. Las firmas y checksums
acompañan el instalador. El SRT conserva texto y tiempos; los estilos se incluyen en MP4.
