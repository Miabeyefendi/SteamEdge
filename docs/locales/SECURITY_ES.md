[← Volver al README](./README_ES.md)

# Política de seguridad

[English](../../SECURITY.md) · [Türkçe](../../SECURITY.md#part-b---türkçe) · [Deutsch](./SECURITY_DE.md) · **Español** · [简体中文](./SECURITY_ZH.md) · [Русский](./SECURITY_RU.md)

> Esta es una traducción de cortesía. **La versión que prevalece es la inglesa**, en
> [SECURITY.md](../../SECURITY.md). Si ambas difieren, vale la inglesa.

Responsable: **Mustafa Ihsan Albayrak (@miabeyefendi)** - https://github.com/Miabeyefendi

> **Aviso importante.** Este proyecto no es un producto con soporte comercial. No tiene
> un equipo de guardia las 24 horas, ni un acuerdo de nivel de servicio (SLA), ni soporte
> de pago. Es un proyecto independiente, de código abierto y hecho por afición. Ajusta tus
> expectativas en consecuencia.

---

### 1. Alcance y base legal

Muchos de estos proyectos son herramientas de automatización, scrapers, extensiones de
navegador o utilidades que interactúan con plataformas de terceros (por ejemplo Instagram,
Letterboxd, Steam, Discord, GitHub y similares). Por eso:

- **Eres responsable de tu propio uso.** Cualquier pérdida de datos, avería, restricción de
  cuenta, bloqueo de IP o consecuencia legal derivada de ejecutar este software es
  responsabilidad exclusivamente tuya, como operador y usuario final.
- **El código es una herramienta neutral.** Publicar código fuente es una expresión de
  técnica de programación para uso educativo y personal. No es una instrucción para
  infringir ninguna ley ni las condiciones de uso de ninguna plataforma.
- **Sin afiliación.** Las plataformas de terceros que un proyecto menciona o a las que se
  dirige no están afiliadas ni asociadas con el responsable, ni lo respaldan. Todas las
  marcas pertenecen a sus respectivos titulares y se citan solo con fines de identificación
  e interoperabilidad.
- **La garantía y la responsabilidad** se rigen por el archivo [LICENSE](../../LICENSE)
  (AGPL-3.0 más la exención complementaria). El software se ofrece "tal cual", sin
  garantía, y la responsabilidad del autor queda excluida en la máxima medida que permita
  la ley aplicable.

Esta política no crea ninguna garantía, obligación de soporte ni responsabilidad nueva más
allá de lo que ya dice la LICENSE.

### 2. Versiones compatibles

Es un proyecto hecho por afición, así que no se llevan correcciones a versiones antiguas.
Las correcciones de seguridad se aplican solo al código más reciente de la rama principal.

| Versión / rama | Estado | Notas |
| :-- | :-- | :-- |
| `main` (última versión) | Con soporte | Los problemas críticos se corrigen solo en la rama activa. |
| `beta` / `dev` | Experimental | En desarrollo activo, sin garantía de seguridad. |
| Etiquetas antiguas / versiones pasadas | Sin soporte | Las vulnerabilidades de versiones antiguas no se corrigen: actualiza. |

### 3. Modelo de amenazas: qué cuenta como vulnerabilidad

Para no perder tu tiempo ni el mío, conviene aclarar qué es y qué no es un problema de
seguridad.

**Dentro del alcance (informa, por favor):**
- El software filtra tus claves de API, contraseñas, tokens o cookies de sesión a un
  tercero.
- Una vulnerabilidad real de ejecución remota de código (RCE), inyección o cross-site
  scripting (XSS), o cualquier puerta trasera.
- Una vulnerabilidad que dé acceso a los servidores o cuentas del propio responsable.
- El uso de una dependencia con una vulnerabilidad conocida que sea realmente explotable en
  este código.

**Fuera del alcance (NO lo comuniques como problema de seguridad):**
- "Dejé el bot 24 horas seguidas y bloquearon mi cuenta." Es una consecuencia del uso, no
  una vulnerabilidad.
- La herramienta deja de funcionar porque un sitio web cambió su interfaz o su API.
- El código fuente se puede leer o analizar con ingeniería inversa. Es abierto a propósito;
  es normal que se pueda leer.
- Hallazgos teóricos de un escáner automático sin un efecto práctico demostrado en este
  código.

### 4. Cómo informar de una vulnerabilidad

Para todo lo que esté dentro del alcance hay un único camino correcto.

**NO abras un issue, una discusión ni un pull request público para un informe de
seguridad.** Hacerlo público pone en riesgo a todos los usuarios antes de que exista una
corrección.

En su lugar:

1. **Contacta conmigo en privado y directamente** con los datos de mi perfil de GitHub o
   por mensaje directo a **@miabeyefendi** en las cuentas enlazadas allí (por ejemplo
   Discord o X/Twitter).
2. Empieza el mensaje con **`[SECURITY VULNERABILITY]`**, seguido si quieres del nombre del
   repositorio, para distinguirlo fácilmente del spam.
3. Incluye lo siguiente para poder reproducir el problema:
   - el archivo y las líneas afectadas;
   - instrucciones claras, paso a paso, para reproducirlo (una prueba de concepto);
   - el efecto realista (por ejemplo: "esto permite a un atacante robar tokens de
     usuarios");
   - tu entorno (sistema operativo, versión del entorno de ejecución, navegador, etc.).

### 5. Divulgación coordinada y reconocimiento

- **Sin recompensas.** Esto no es una empresa, así que no esperes un premio en dinero.
- **Reconocimiento a quien lo merece.** Cuando un informe se verifique y se publique la
  corrección, aparecerás con tu nombre en las notas de la versión y en el README, salvo que
  prefieras el anonimato, que respetaré.
- **Ten paciencia.** Mantener el problema en privado hasta que salga la corrección es la
  base de una divulgación coordinada de buena fe. Dame un tiempo razonable para responder y
  corregirlo antes de mencionarlo en público.

### 6. Protección para la investigación de buena fe

Si actúas de buena fe para encontrar y comunicar una vulnerabilidad según esta política, sin
violar la privacidad de los usuarios, sin destruir datos, sin degradar el servicio para otras
personas y sin acceder a más datos de los necesarios para demostrar el problema, no
emprenderé ni apoyaré ninguna acción contra ti por esa investigación, en la medida en que
esté bajo mi control. Esta protección no autoriza pruebas contra plataformas de terceros ni
contra ningún sistema que no sea tuyo o que no tengas permiso para probar.
