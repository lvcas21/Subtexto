# Colaborar en Subtexto

Cada tarea empieza en un issue del [roadmap](ROADMAP.md). Crear su rama antes de
editar, partiendo de `main` actualizado. Ejemplos: `feat/5-bordes-subtitulos`,
`fix/123-guardado` o `chore/12-pr-reviews`. Para tareas dependientes, integrar
primero la dependencia o dejar explícita la base temporal y cambiarla a `main`
antes de fusionar.

## Flujo de una tarea

1. Mover el issue a **En curso** en el [Kanban](https://github.com/users/lvcas21/projects/1/views/3).
2. Trabajar en su rama y abrir una PR borrador si todavía falta implementación.
3. Completar la plantilla con el cambio, la evidencia y `Closes #numero`.
4. Cuando esté lista, quitar el estado borrador y pasar la tarea a **En revisión**.
5. Revisar los comentarios de CodeRabbit y corregir los problemas comprobados.
   Justificar las sugerencias descartadas; una respuesta de IA no sustituye las pruebas.
6. Esperar a los checks **Rust format**, **Editor tests** y **Windows quality** del
   último commit. Resolver las conversaciones antes de fusionar.
7. El propietario decide el merge usando **Squash and merge**. No hay auto-merge.
   Después, eliminar la rama, cerrar el issue y pasar su tarjeta a **Hecho**.

`main` requiere PR y checks obligatorios. No se requiere una aprobación de otro
usuario mientras el proyecto tenga un único mantenedor: GitHub no permite que el
autor apruebe su propia PR. CodeRabbit no aprueba automáticamente las PRs.

## Verificación local

```powershell
node scripts/cargo.cjs fmt --all -- --check
node scripts/cargo.cjs clippy --workspace --all-targets --locked -- -D warnings
node scripts/cargo.cjs test -p subtexto-core --locked
node --test tests/*.test.mjs
node scripts/cargo.cjs build -p subtexto-desktop --locked
```

Las pruebas del editor no requieren paquetes npm. Los scripts Cargo aprovechan
el toolchain local si está instalado y, en otro caso, el Rust disponible en PATH.
CI compila Windows/Tauri en un runner Windows con MSVC; no publica instaladores.

Los cambios en medios, interfaz o empaquetado también requieren las verificaciones
específicas del [README](README.md): las pruebas rápidas de CI no ejecutan Whisper,
FFmpeg ni un instalador con los recursos externos.

## Revisor gratuito

[CodeRabbit ofrece revisiones gratuitas para repositorios públicos](https://www.coderabbit.ai/oss).
La configuración versionada está en [.coderabbit.yaml](.coderabbit.yaml): español,
revisión automática de PRs listas hacia `main`, sin autoaprobación.

La GitHub App debe estar instalada y tener acceso a **Subtexto**. La presencia del
archivo YAML por sí sola no instala ni activa el servicio. El propietario completa
la autorización en [instalar CodeRabbit](https://github.com/apps/coderabbitai/installations/new),
seleccionando **Only select repositories → Subtexto**. Si ya estaba instalada,
configurar esa instalación para incluir el repositorio.

Después de instalar, abrir una PR lista o pedir `@coderabbitai review` en una
existente. Confirmar que el bot publica una revisión antes de dar la integración
por terminada. No se necesita guardar un PAT de CodeRabbit en GitHub Actions.
Si cambia la visibilidad del repositorio, comprobar las condiciones del plan antes
de continuar; no se autoriza contratar un plan de pago.
