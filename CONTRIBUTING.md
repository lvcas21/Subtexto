# Colaborar en Subtexto

Cada tarea empieza en un issue del roadmap. Crear su rama desde main actualizado.
Integrar primero sus dependencias cuando sea necesario.

## Flujo de una tarea

1. Mover el issue a En curso en el Kanban.
2. Trabajar en su rama y abrir una PR borrador si falta implementación.
3. Completar la plantilla con el cambio, evidencia y Closes #numero.
4. Pasar la tarea a En revisión cuando esté lista.
5. Revisar el diff y los criterios de aceptación. Corregir los fallos comprobados
   y añadir una regresión para los problemas encontrados.
6. Esperar los checks Rust format, Editor tests, Windows quality y Media and browser tests
   del último commit. Resolver las conversaciones pendientes.
7. Con la revisión y los checks listos, dejar la PR abierta para que `lvcas21`
   revise la versión final. El propietario hace el squash o autoriza explícitamente
   que Codex lo haga para esa PR. Si el diff cambia después del visto bueno,
   presentar la nueva versión al propietario antes de integrarla.
8. Eliminar la rama y pasar el issue a Hecho al integrar.

La regla de `main` bloquea los pushes directos y exige PR, checks aprobados y
merge por squash. El merge automático está desactivado. El visto bueno del
propietario es parte del flujo de trabajo. GitHub exige cero aprobaciones formales
mientras haya un solo mantenedor, porque el autor no puede aprobar su propia PR.

## Verificación local

Instalar las dependencias con npm ci --ignore-scripts y preparar Chrome mediante
npx playwright install chrome. Playwright está fijado en package-lock.json.

- node scripts/cargo.cjs fmt --all -- --check
- node scripts/cargo.cjs clippy --workspace --all-targets --locked -- -D warnings
- node scripts/cargo.cjs test -p subtexto-core --locked
- node --test tests/*.test.mjs
- node scripts/cargo.cjs build -p subtexto-desktop --locked
- npm run test:ui
- npm run test:silence

Las pruebas de navegador usan Chrome y FFmpeg/FFprobe del runtime configurado o del
PATH. En Linux, instalar FFmpeg desde los paquetes de la distribución. Los scripts
Cargo utilizan el toolchain local cuando está disponible o el Rust instalado en PATH.

CI ejecuta navegador y FFmpeg en Linux y compila el escritorio en Windows. Guarda
capturas y trazas durante siete días si falla una prueba de medios. La transcripción
Whisper y el instalador con sus recursos se comprueban antes de publicar. Esas dos
comprobaciones todavía no se ejecutan automáticamente en CI.

## Revisiones y publicaciones

CodeRabbit conserva su configuración con revisiones y respuestas automáticas
desactivadas. La aplicación puede seguir instalada. Sus cuotas y aprobación no forman
parte de los requisitos de integración. No se contrata un plan de pago.

Main acumula tareas completas y comprobadas. Los releases agrupan cambios validados
para los usuarios. El procedimiento está en [RELEASING.md](RELEASING.md).
