# 🛠️ SteamEdge para desarrolladores

[English](../DEVELOPERS.md) · [Türkçe](./DEVELOPERS_TR.md) · [Deutsch](./DEVELOPERS_DE.md) · **Español** · [简体中文](./DEVELOPERS_ZH.md) · [Русский](./DEVELOPERS_RU.md)

[← Volver al README](./README_ES.md)

Cómo está organizado el código, cómo ejecutarlo y probarlo, y las costumbres que sigue el proyecto. Para saber cómo enviar un cambio (licencia, pull requests), lee antes [Contribuir](./CONTRIBUTING_ES.md).

## Dos versiones, dos ramas

| Rama | Qué contiene |
|---|---|
| `main` | La versión Rust en `rust/`, los documentos y las capturas |
| `electron` | La versión Electron (5.0.0) con sus pruebas, sus scripts de compilación y su propia copia de esta página |

Los comentarios del código Rust nombran archivos como `src/main/js/hours.js`: están en la rama `electron`, y la versión Rust sigue sus reglas. El resto de esta página trata de `main`. Para la versión Electron:

```bash
git clone -b electron https://github.com/Miabeyefendi/SteamEdge.git
cd SteamEdge
npm install
npm start
```

## Preparación

Necesitas Windows 10 (1903) o posterior, Rust 1.100 con la toolchain `x86_64-pc-windows-gnu` y MinGW-w64 en el `PATH` (`gcc` y `windres`). Node.js e Inno Setup solo hacen falta para empaquetar.

```bash
git clone https://github.com/Miabeyefendi/SteamEdge.git
cd SteamEdge/rust
cargo run -p steamedge
```

| Comando (en `rust/`) | Qué hace |
|---|---|
| `cargo test` | Ejecuta todas las pruebas, incluida la que compara los cinco diccionarios |
| `cargo clippy --all-targets` | Comprobaciones estáticas |
| `cargo fmt --check` | Formato |
| `cargo build --release -p steamedge` | El exe de la versión |
| `node package.js` | Empaqueta ese exe en `releases/`: la carpeta, el zip y el Setup |

Los tres primeros deben pasar antes de abrir un pull request.

## Organización

```
rust/steam-core/         Steam sin ventana: inicio de sesión, conexión, farmeo, logros, mercado, búsqueda de versiones
rust/ui/src/             la ventana (GPUI), un archivo por página: card.rs, hours_page.rs, inventory_page.rs...
  kit.rs, theme.rs       las partes comunes de las páginas y los dos temas
  shell.rs, frame.rs     barra de título, barra superior, menú lateral
  engine/                lo que funciona detrás de las páginas: cuentas, tareas, horarios, almacenamiento, copia de seguridad
rust/ui/lang/            los cinco diccionarios
rust/ui/*.json           ajustes por defecto y los nombres antiguos de las claves renombradas
rust/ui/assets/, fonts/  icono, logo, Geist
rust/vendor/             steam-vent con cuatro cambios, descritos en rust/Cargo.toml
rust/changelog/          las notas de versión
rust/package.js          el empaquetado, con setup.iss y setup-art/ para el Setup
assets/, design/         insignias y botones del README, capturas
```

- **Steam es la única fuente.** Un número que no se puede obtener se muestra como un guion, nunca se estima.
- **Los datos están junto al ejecutable** (`settings/`, `cache/`, `logs/`), con los mismos archivos y claves que la versión Electron.
- **Las tareas corren en el motor,** por cuenta. Las páginas solo las inician, las detienen y las muestran, así que una tarea sigue con la ventana oculta.

## Costumbres

- **El código, en inglés:** identificadores, comentarios, mensajes de registro, claves de ajustes y nombres de archivo. Los comentarios dicen por qué, no qué.
- **El texto de la interfaz es la excepción.** Su idioma de origen es el turco, y el texto turco es la clave de la entrada en los cinco archivos de `rust/ui/lang/` (`en`, `de`, `es`, `zh`, `ru`). Un texto nuevo necesita una entrada en los cinco, si no `cargo test` falla. No uses como clave una palabra corta y general (traduciría la misma palabra en otros sitios).
- **Renombrar datos guardados.** Si renombras una clave que se escribe en `settings/` o `cache/`, añade el nombre antiguo a `rust/ui/key-migration.json` para que los archivos de versiones anteriores sigan funcionando.
- **Ninguna dependencia sin motivo.** Pregunta antes de añadir una.
- **Un secreto nunca va en un archivo del repositorio.** Ni un token, ni una cookie, ni una clave. Tampoco en el registro.
- Un cambio en la interfaz se mira en los dos temas, en una ventana estrecha y en una ancha.

## Versiones

Cada versión tiene una nota en `rust/changelog/<versión>.md` (será el texto de la publicación), el número en `rust/Cargo.toml`, una compilación, un paquete y el SHA-256 de los archivos en el README. Las versiones Rust llevan la etiqueta `rust-<versión>` y las de Electron solo el número. Los cambios llegan a `main` con un pull request que pasa CodeQL.
