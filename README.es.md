<div align="center">

<img src="docs/icon.png" width="80" alt="" />

# RigSweep

**Espacio para tus agentes.** Libera RAM, CPU y disco en equipos Windows de desarrollo saturados por sesiones de agentes de IA.

**[🌐 Sitio web](https://rigsweep.com)** · **[⬇️ Descargar](https://github.com/yobotn/rigsweep/releases/latest)** · **[📖 FAQ antivirus](#falsos-positivos-del-antivirus)**

[🇬🇧 English](README.md) · [🇩🇪 Deutsch](README.de.md) · 🇪🇸 Español · [🇫🇷 Français](README.fr.md) · [🇮🇹 Italiano](README.it.md) · [🇧🇷 Português](README.pt-BR.md) · [🇷🇺 Русский](README.ru.md) · [🇯🇵 日本語](README.ja.md) · [🇰🇷 한국어](README.ko.md) · [🇨🇳 简体中文](README.zh-CN.md) · [🇸🇦 العربية](README.ar.md)

![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows)
![Rust + Tauri 2](https://img.shields.io/badge/Rust-Tauri%202-orange?logo=rust)
![License: MIT](https://img.shields.io/badge/License-MIT-green)
![Price: free](https://img.shields.io/badge/price-free-brightgreen)

<img src="docs/screenshots/tour-es.gif" alt="Limpieza dev de RigSweep" width="860">

</div>

---

## Por qué lo creé

<!-- Generated from docs/locales (story.*, stat.*) by scripts/prerender-site.js. Edit it there. -->

En la era de la IA un portátil de desarrollo ya no ejecuta una sola cosa. Un día normal significa varias sesiones de Claude Code en distintas terminales, un servidor dev por proyecto, watchers de compilación y un navegador lleno de documentación y previsualizaciones.

Cada sesión lanza más procesos, y muchos siguen ejecutándose después de cerrar la terminal. El Administrador de tareas solo muestra una pared de node.exe, python.exe y chrome.exe, sin decir a qué sesión o proyecto pertenecen.

- 🌐 Chrome (37 procesos): **6.5 GB**
- ⬢ Node + Claude (14 procesos): **2.5 GB**
- 🧩 Servicios de Windows en ejecución: **~150**
- 💾 Carpetas target de Rust (3 proyectos): **~120 GB**
- 🌿 Worktrees de git (1 proyecto): **~30 GB**

*Medido en el portátil de 32 GB del autor en plena jornada de trabajo.*

Luego miré el disco. Estaba desarrollando tres apps en Rust a la vez: el propio RigSweep, [KeepRun](https://github.com/yobotn/keeprun) (mantiene apps de Node, .NET y Python funcionando como servicios de Windows) y [Focuside](https://github.com/yobotn/focuside) (un IDE enfocado para agentes de programación con IA). La carpeta `target` de cada proyecto había llegado a unos **40 GB**, es decir, **~120 GB** en total, todo salida de compilación que Cargo nunca limpia por sí solo. Y un solo proyecto tenía unos **30 GB** en worktrees de git: copias extra que los agentes crearon para tareas en paralelo, cada una con su propia salida de compilación, que seguían ahí mucho después de fusionar el trabajo. La pestaña **Disco dev** lo encontró todo en un solo análisis.

Nada de eso era un virus ni basura. Eran los restos normales de trabajar con agentes de IA, más cosas de Windows en segundo plano que un equipo de desarrollo no necesita. Las apps “aceleradoras de PC” que ya existían o hacen cosas irreversibles que dan miedo o no saben nada de flujos de desarrollo, así que construí la herramienta que yo quería.

> **RigSweep muestra qué está usando realmente tu equipo, barre lo que sobra y que cada cambio sea reversible.**

---

## Funciones

### Limpieza dev: procesos dev olvidados en cualquier stack
Encuentra **servidores dev, daemons de compilación y CLI de agentes de IA** y agrupa cada uno con **todo su árbol de procesos**, carpeta del proyecto, antigüedad, RAM y puertos en escucha.

| Stack | Qué encuentra |
|---|---|
| ⬢ Node · Bun · Deno | servidores dev (Vite, Astro, Next…), watchers, esbuild |
| 🐍 Python | uvicorn, Flask, Django, Jupyter, Streamlit, Celery, procesos de venv, servidores MCP en Python |
| ☕ Java | daemons de Gradle y Kotlin, Maven, Spring Boot, Quarkus |
| 🟣 .NET | `dotnet watch/run`, servidor de compilación Roslyn, nodos de MSBuild sobrantes |
| 💎 Ruby · 🐘 PHP · 🦀 Rust · 🐹 Go | `rails`/`ruby`, `php -S`/artisan, `cargo watch/run`, `go run` |
| 🤖 CLI de agentes | Claude Code, Codex, Gemini CLI, opencode, Aider, Goose |
| 🔌 Servidores MCP | servidores que inició tu agente (`@modelcontextprotocol/*`, `@playwright/mcp`, `mcp-server-*`, FastMCP…) y que siguieron en ejecución cuando el agente terminó, incluso detrás de un lanzador `cmd /c npx` |
| 🌐 Navegadores automatizados | Chrome y Edge de Playwright / Puppeteer / `--headless` con todo su árbol de procesos de representación. Tu propio navegador nunca aparece |
| 🐧 WSL 2 / Docker | la VM de Linux (`vmmemWSL`), que se apaga limpiamente con `wsl --shutdown` y nunca se preselecciona |

Python y Java también ejecutan apps de escritorio normales, así que en esos casos solo se listan los procesos con una firma clara de desarrollo.

- 🧟 **Huérfano**: su terminal se cerró pero el proceso siguió en ejecución. Se preselecciona aunque siga ocupando un puerto (el clásico `localhost:3000` zombi).
- 🔌 **Servidor MCP**: se marca en cada fila que lo es, para distinguir el servidor de herramientas que dejó un agente de tu propio servidor dev.
- 👯 **Copia antigua**: un servidor MCP del que también se ejecuta una copia más nueva (por ejemplo, en tu sesión de agente actual) queda marcado, para que el sobrante sea fácil de identificar.
- 📈 **Medidor en vivo**: la RAM y la CPU se miden cada 2 segundos mientras RigSweep está en ejecución (ventana o área de notificación). Justo después de una limpieza, manual o automática, muestra **cuánta RAM se recuperó de verdad** y la CPU antes → después, medida y no estimada.
- 🌡️ **Seguimiento de temperatura**: las temperaturas de CPU y GPU aparecen en directo en el Panel con la tendencia y el máximo de los últimos 5 minutos, y un aviso si el equipo se mantiene por encima de 90 °C. La GPU usa el mismo contador que el Administrador de tareas; la CPU, la zona térmica ACPI (sin instalar ningún controlador ni requerir permisos de administrador; aproximada en muchos equipos de sobremesa). Haz clic en el recuadro para cambiar entre °C y °F.
- 💤 **Inactivo**: sin actividad de CPU durante mucho tiempo. Los runtimes sin ningún puerto abierto se preseleccionan. Una **sesión de agente inactiva en una terminal abierta nunca se preselecciona**, porque solo te está esperando (y `claude --resume` la recupera de todos modos).
  El tiempo que cuenta como inactivo se define en **Configuración** (en minutos, 120 de forma predeterminada; p. ej., 5).
- 🧹 **Limpieza automática** (desactivada de forma predeterminada, en Configuración): cada minuto, RigSweep finaliza los runtimes dev inactivos que ha visto sin uso de CPU durante todo el período de inactividad. Las CLI de agentes, la VM de WSL/Docker y los procesos del editor nunca se finalizan automáticamente, y cada árbol finalizado queda registrado en el Historial.
- 🟠🔴 **Indicador en el área de notificación**: el icono del área de notificación (y el botón de la barra de tareas mientras la ventana está abierta) muestra un punto naranja cuando los procesos dev inactivos ocupan ≥ 1 GB y un punto rojo a partir de ≥ 2 GB. Pasa el puntero por el icono para ver cuánto. Los umbrales se definen en Configuración, donde también se puede desactivar el punto.
- ♻️ **Daemon de compilación**: los servidores de Gradle, Kotlin y Roslyn están pensados para quedarse en segundo plano. Finalizarlos no hace daño; se reinician en la siguiente compilación.
- 🔒 **Bloqueado**: los procesos que pertenecen a **VS Code, Cursor, JetBrains, Visual Studio…** (tus servidores de lenguaje) o a una app de escritorio nunca se pueden finalizar desde aquí.
- 🎯 **Una fila o varias**: marca las filas y haz clic en **Finalizar seleccionados**, o usa el botón **Finalizar** de una sola fila. Las dos opciones muestran la misma confirmación, con lo que se va a liberar.
- ✅ Nada se finaliza sin tu confirmación, y antes de cada cierre se comprueba que el PID no se haya reutilizado.

### Disco dev: node_modules, cachés y worktrees
Los proyectos antiguos conservan gigas de `node_modules`, `.next`, `target`, `bin/obj` y `.venv` mucho después de que dejes de trabajar en ellos, las cachés de paquetes no paran de crecer y las herramientas y agentes de IA van dejando cachés y worktrees por el camino. RigSweep lo encuentra todo y borra lo que elijas.

- 🗂️ **Proyectos**: carpetas de compilación y de dependencias de Node, Rust, .NET, Java/Gradle/Maven y Python. Una carpeta solo cuenta si su archivo de proyecto está al lado (`package.json`, `Cargo.toml`, `*.csproj`, `pyvenv.cfg`…), así que nunca se toca una carpeta `build` cualquiera. Solo se preseleccionan los proyectos que nadie ha editado en 30 días (ajustable), y los que usa un proceso en marcha quedan bloqueados 🔒.
- 📦 **Cachés de paquetes**: npm, npx, pnpm, Yarn, Bun, pip, uv, Cargo, Go, NuGet, Gradle, Maven, Playwright, Puppeteer, Hugging Face. uv y Go se limpian con sus propios comandos (`uv cache prune`, `go clean`); en Playwright y Puppeteer solo se quitan las versiones antiguas del navegador y se conserva la más reciente.
- 🎮 **GPU y aprendizaje automático**: cachés de shaders de NVIDIA, AMD, Intel y DirectX, la caché de cómputo de CUDA, los modelos de PyTorch Hub y sus extensiones compiladas, la caché de kernels de Triton y los paquetes de conda que no se usan (con `conda clean --all`). Los modelos de Ollama y LM Studio se muestran con su tamaño, pero nunca se borran.
- 🤖 **Herramientas de IA y editores**: las cachés de Cursor, VS Code, Windsurf, la app de escritorio de Claude, Codex y ChatGPT, que se saltan mientras la app está abierta. También pueden irse la copia de estado y los checkpoints antiguos de Cursor (nunca preseleccionados). El historial de chats (la base de datos de chats de Cursor, las sesiones de Codex) solo se muestra con su tamaño, para que veas a dónde se fue el espacio. Si desinstalas Cursor, su base de datos de chats y sus checkpoints pueden ir a la Papelera de reciclaje.
- 🗂️ **Chats de Claude Code**: los chats de cada proyecto y las copias de archivos que Claude Code guarda para deshacer cambios, junto con la carpeta en la que se iniciaron. Los chats de un proyecto cuya carpeta ya no existe (borrada, renombrada, una carpeta temporal) aparecen primero y van a la Papelera de reciclaje, nunca preseleccionados; los que Claude Code está usando se saltan. ¿Solo cambiaste el nombre del proyecto o lo moviste? **Mover** lleva sus chats y su memoria a la carpeta de chats de la nueva ruta, para que `/resume` los encuentre ahí.
- 🌿 **Worktrees de git**: los worktrees que crearon Claude Code, Cursor, Codex o tú mismo, con su rama, su repositorio y cuánto tiempo llevan sin usarse. Se quitan con `git worktree remove`, que se niega si hay trabajo sin confirmar o archivos sin seguimiento; la rama y sus commits se conservan. Los archivos que git ignora y que también se irían (como `.env`) aparecen antes en una lista, y los worktrees nunca se preseleccionan. ¿No estás seguro? **Comprobar con IA** ejecuta en solo lectura la CLI de IA que ya usas (Claude Code, Codex, Gemini CLI o Grok): RigSweep le pasa lo que sabe git (cambios, archivos ignorados, commits sin subir, stashes), solo puede leer archivos y su veredicto SAFE / NOT SAFE aparece en la fila. ¿No tienes ninguna? Entonces copia el prompt para tu agente.
- 🖥️ **Restos de Windows**: tus archivos temporales y los de Windows que llevan 7 días sin tocarse, las descargas de Windows Update, los archivos de Optimización de distribución, los volcados de memoria y los informes de errores, la caché de miniaturas y la Papelera de reciclaje (nunca viene marcada). Windows.old solo se muestra con su tamaño.
- 🐳 **Discos virtuales de Docker y WSL**: el `.vhdx` de Docker Desktop y el de cada distro de WSL crecen y nunca se encogen solos. **Compactar** los reduce a lo que Linux usa de verdad. Antes se cierra Docker Desktop y se apaga WSL, y no se borra nada de dentro del disco.
- 🎯 **Selección automática**: en la propia pestaña Disco dev eliges cuánto tiempo debe pasar un proyecto sin tocarse (de 3 a 365 días), qué carpetas se marcan (resultados de compilación, dependencias, cachés de paquetes) y un tamaño mínimo.
- 🚫 **No limpiar nunca**: puedes desactivar cualquier caché. Las que implican una descarga grande (Playwright, Puppeteer, Hugging Face, Gradle, Maven, paquetes de NuGet, módulos de Go) vienen desactivadas.
- 🙈 **Exclusiones**: AppData, las carpetas de herramientas de tu perfil (`.cargo`, `.nvm`, `.vscode`…), `.git` y Windows se omiten siempre. Añade tus propias rutas o nombres de carpeta (`vendor`, `old-*`) en Ajustes, o pulsa **Excluir** en un proyecto.
- 💽 **Medidor de la unidad**: Disco dev, Limpieza de navegadores y el Panel se abren con el espacio libre de tu unidad ahora y después de limpiar ("58 GB libres → 81 GB libres") y un gran botón **Liberar X GB**. El Panel suma todo lo que encontraron los análisis.
- 🔁 **Limpiar automáticamente** (Configuración → Disco dev, desactivado por defecto): una vez por semana, y si quieres también cuando a C: le quede menos espacio del que elijas, RigSweep vacía solo las cachés que se reconstruyen solas. Nunca proyectos, la Papelera ni descargas lentas.
- 🖱️ **Clic derecho en una carpeta** (Configuración → Disco dev, desactivado por defecto): «Liberar espacio con RigSweep» en el menú del Explorador de archivos abre Disco dev examinando solo esa carpeta: node_modules, target, resultados de compilación y worktrees. En Windows 11 está en «Mostrar más opciones».
- ⏸️ **Pausa, reanuda o detén** una limpieza larga y síguela con una barra de progreso. Si un reinicio la interrumpe, puede continuar donde se quedó.
- ✅ Por defecto analiza tu perfil de usuario (Escritorio, Documentos, Descargas, OneDrive…). No se borra nada sin tu confirmación, y cada carpeta se vuelve a comprobar justo antes de borrarla.

### Hardware: una pestaña en lugar de cuatro herramientas
Lo básico para lo que normalmente abrirías CPU-Z, GPU-Z, CrystalDiskInfo y CrystalDiskMark, leído directamente de Windows. No se instala ningún controlador.

- 💽 **Estado de los discos**: En buen estado / Desgastándose / Problema para cada disco, con vida restante, temperatura, horas encendido y errores sin corregir. Si un disco empieza a fallar, aparece un aviso en el panel.
- ⚡ **Prueba de velocidad**: lectura y escritura secuenciales y lecturas aleatorias 4K, por unidad. Escribe un archivo temporal de 512 MB y luego lo elimina.
- 🧮 **CPU, GPU, memoria**: modelo, núcleos e hilos, caché, virtualización (necesaria para WSL 2 y Docker), memoria de vídeo y controlador, tipo de RAM, velocidad y ranuras libres.
- 🔋 **Sistema y batería**: placa base, BIOS, compilación de Windows, tiempo encendido y desgaste de la batería en portátiles.

<img src="docs/screenshots/hardware.png" alt="Hardware" width="860">

### GPU e IA: qué se ejecuta en tu tarjeta gráfica y tu NPU
Lo que hace cada aplicación en la GPU y la NPU, leído de los mismos contadores que usa el Administrador de tareas. No se instala nada, y mientras la página está cerrada no se consulta nada.

- 🎮 **Por adaptador**: uso, memoria dedicada y compartida en uso y, en modo Pro, un medidor por cada motor activo (3D, Compute, Copy, Video…).
- 📋 **Por aplicación**: uso de GPU, motor y memoria de vídeo dedicada de cada aplicación que usa la GPU, y en modo Pro también la memoria compartida.
- 🧠 **NPU**: la unidad de procesamiento neuronal aparece junto a las GPU, y el uso de NPU de cada aplicación se muestra al lado de su uso de GPU.
- 🤖 **Carga de IA**: los entornos de IA locales en ejecución (Ollama, LM Studio, llama.cpp, Jan, LocalAI, KoboldCpp, ComfyUI, vLLM, Python con PyTorch o Transformers…) y la memoria de vídeo que ocupan. En Ollama también se listan los modelos cargados y la VRAM que ocupa cada uno.

<img src="docs/screenshots/gpu.png" alt="GPU e IA" width="860">

### Informe de mejora: antes y después reales
Nada de cifras falsas como "tu PC es un 87 % más rápido". RigSweep **mide** tu equipo y compara dos capturas: RAM usada/libre, CPU media, número de procesos, servicios en ejecución, RAM de Chrome y RAM de Node/agentes.

- 📸 Se toma una **línea base** automáticamente antes de tu primer ajuste.
- 🔁 Se toma un par **antes/después** en cada Limpieza dev.
- 📋 **Copiar como Markdown** para compartir tu resultado en un issue, una publicación o este README.

### Asistente de pestañas para Chrome
Una app de escritorio **no puede** cerrar pestañas de Chrome, así que RigSweep incluye una pequeña extensión ([`chrome-extension/`](chrome-extension/)) sin acceso a la red y solo con los permisos `tabs` / `storage` / `alarms`:
- 💤 **Suspender pestañas inactivas**: libera su memoria, pero la pestaña se queda en la barra de pestañas
- 🧹 **Cerrar pestañas duplicadas**
- 🎯 **Cerrar pestañas por patrón**, como `localhost:*` o `*.vercel.app`
- ⏰ **Suspensión automática** cada 10 minutos (opcional)

### Ajustes de Windows reversibles
Un catálogo seleccionado ([`catalog/tweaks.json`](src-tauri/catalog/tweaks.json)) de telemetría, Xbox, indexador de búsqueda, apps en segundo plano, exclusiones de Defender para carpetas dev, plan de energía y más, cada uno con un nivel de riesgo:

| Nivel | Significado |
|---|---|
| 🟢 `safe` | Sin efectos secundarios apreciables (preseleccionado) |
| 🟡 `moderate` | Pequeña contrapartida, explicada |
| 🔴 `caution` | Desactiva una función; debes confirmarlo |

<img src="docs/screenshots/tweaks.png" alt="Ajustes" width="860">

- 💾 **Cada valor original se guarda** en SQLite antes del primer cambio. Puedes restaurar un ajuste, una categoría o todo.
- 🛟 Se crea un **punto de restauración del sistema** antes de la primera aplicación.
- 🔁 Un **vigilante** vuelve a aplicar los ajustes que una actualización de Windows revirtió sin avisar, y cuenta cuántas veces ocurre.
- 🧭 **Edge no vuelve**: desinstala Edge desde Configuración y un ajuste impide que Edge Update o Windows Update lo reinstalen. No se toca el runtime de WebView2 que necesitan otras aplicaciones.
- 🚫 Nunca se tocan: Windows Update, el motor de Defender, RPC/DCOM/LSA ni otros ~60 servicios esenciales ([`PROTECTED_SERVICES`](src-tauri/src/catalog.rs)).

### Analizador de procesos
CPU / RAM / disco por proceso, y **qué servicios se ejecutan dentro de cada `svchost.exe`**. Deshabilita un servicio o finaliza un proceso directamente desde la lista (los elementos esenciales están bloqueados 🔒). Cada aplicación se muestra con su propio icono.

- ❓ **¿Por qué?**: haz clic en un proceso para ver qué es: CPU, memoria, disco, subprocesos, fabricante, archivo y línea de comandos, qué programa lo inició y qué programas inició él. Los procesos conocidos de Windows (Defender, Windows Search, Windows Update, svchost, WMI…) vienen con una explicación clara de por qué se ponen a trabajar.
- 🛡️ **Qué está analizando Defender**: el Panel muestra **Ver por qué** junto a un proceso que usa mucha CPU, y antes todavía junto a Microsoft Defender. Para Defender, **Registrar lo que analiza** lo observa durante 20 segundos y lista las carpetas, los tipos de archivo y los procesos que provocaron los análisis. Si casi todo viene de tu trabajo de desarrollo, te lleva al ajuste de exclusiones de Defender para carpetas dev.

<img src="docs/screenshots/processes.png" alt="Procesos" width="860">

### Inicio: lo que el Administrador de tareas no muestra
La lista de aplicaciones de arranque del Administrador de tareas omite casi todo lo que se inicia con Windows. RigSweep lo muestra todo, salvo los componentes del propio Windows:

- 🧩 **Servicios de inicio automático** de aplicaciones y controladores (clientes VPN, utilidades del fabricante, actualizadores). Pasan a Manual: ya no se inician al arrancar, pero la aplicación puede iniciarlos cuando la abres.
- ⏰ **Tareas programadas** que se ejecutan al iniciar sesión, al arrancar o según una programación.
- 🚀 **Aplicaciones de arranque** del registro y de la carpeta Inicio, desactivadas con el mismo interruptor que usa el Administrador de tareas.
- 💾 Cada cambio se respalda y puede restaurarse, y si una actualización vuelve a activar una aplicación, la supervisión la desactiva de nuevo.

<img src="docs/screenshots/startup.png" alt="Inicio" width="860">

### Ventanas de consola: ¿qué era esa ventana?
Se abre una ventana de Símbolo del sistema o de PowerShell, se cierra un instante después y nunca sabes qué se ejecutó. **Acelerar → 🪟 Ventanas de consola** las registra todas:

- 🪟 Cada ventana de consola que se abre y se cierra sola en menos de un minuto aparece con el **comando exacto que ejecutó**, aunque solo estuviera abierta unos milisegundos.
- 🔎 **Qué la inició**: la tarea programada (por su nombre), el servicio, la aplicación o el Explorador, además de la cadena completa de procesos padre en Detalles.
- 📜 **Qué se ejecutó dentro**: los programas que inició (por ejemplo, un archivo `.bat` que llama a `curl` y `reg`) y su código de salida.
- 🔁 El mismo comando desde el mismo origen ocupa una sola fila con un contador (×12), así que una tarea que salta cada hora se ve enseguida.
- ⏹ **Desactivar…** deshabilita la tarea programada de terceros que hay detrás, con copia de seguridad y reversible desde Inicio o Ajustes, como cualquier otro cambio de inicio.
- 🙈 Los comandos que se ejecutan ocultos no aparecen, solo las ventanas que de verdad podías ver. RigSweep lee los inicios de procesos del propio flujo de eventos del kernel de Windows (ETW) y no cambia nada por observar. Se desactiva en Configuración → Apariencia y funciones.

### Red: qué aplicación ocupa cada puerto
- 📶 **Por adaptador**: velocidad de descarga y de subida, velocidad del vínculo y tráfico desde el inicio. Windows solo da el recuento de bytes por aplicación a las herramientas que hacen un seguimiento como administrador, así que el tráfico se muestra por adaptador, no por aplicación.
- 🔌 **Por aplicación**: puertos en escucha (TCP y UDP), el número de conexiones abiertas y las direcciones remotas con las que se comunica cada aplicación.
- 🔍 **¿Quién lo está usando?**: escribe un puerto para ver qué proceso lo ocupa, con su línea de comandos, o un archivo o una carpeta para ver qué aplicaciones lo tienen abierto o trabajan dentro. Solo consulta: desde aquí no se finaliza nada.

<img src="docs/screenshots/network.png" alt="Red" width="860">

### Red de desarrollo: abre tu servidor de desarrollo en el teléfono
- 🌐 **La dirección que hay que escribir**: primero la de tu Wi-Fi o Ethernet, luego la de Tailscale. Los adaptadores de WSL, Hyper-V y Docker se dejan fuera, porque ningún otro dispositivo puede llegar a ellos.
- 🔍 **Qué lo impide, paso a paso**: un servidor que escucha solo en localhost (con la opción que lo corrige en Next.js, Vite, Astro, Django, Flask y otros), el Firewall de Windows (sin regla, una regla de bloqueo que quedó al pulsar Cancelar en el aviso «Permitir acceso» de Windows, o una red configurada como red pública), `allowedDevOrigins` de Next.js, scripts de `package.json` fijados a localhost y claves de `.env` que apuntan a localhost (solo los nombres, nunca los valores).
- 🛡️ **Un puerto que se cierra solo**: un puerto TCP, solo en redes privadas y solo para dispositivos de tu red local. Se cierra al cabo de 1 u 8 horas o cuando el servidor se detiene. Desactivar una regla de bloqueo o cambiar una red a red privada son pasos aparte, cada uno con su confirmación y reversible.
- 🤖 **Los arreglos del proyecto los hace tu IA**: **Copiar para tu IA** (o la herramienta MCP `lan_check`) le pasa los pasos a tu agente de programación. RigSweep nunca edita tu proyecto ni cambia el firewall por MCP.

### Buscar: restos y archivos que merecen una segunda mirada
A dónde se fue tu espacio, y tres listas para revisar. No se quita nada que no elijas.

- 📊 **Qué ocupa espacio**: las carpetas más grandes de cualquier unidad, nivel a nivel. Haz clic en una para entrar; *Mostrar* la abre en el Explorador. Solo lee.
- 🚚 **Sacar las cachés de la unidad del sistema**: las cachés de npm, pip, uv, Yarn, Bun, NuGet, Go, Gradle, Playwright, Hugging Face y PyTorch pasan a otra unidad o a un Dev Drive en un clic. RigSweep configura la variable de entorno propia de cada herramienta para tu cuenta.
- 📦 **Programas sin desinstalador**: entradas de Aplicaciones instaladas cuyo desinstalador ya no existe o no hace nada (una aplicación web del navegador que ya se quitó), y carpetas de Program Files que no usa ningún programa instalado, servicio, acceso directo ni tarea. Cada entrada se guarda en un archivo de copia de seguridad antes de quitarla, y las carpetas van a la Papelera de reciclaje.
- 🕒 **Archivos antiguos**: archivos de más de 50 MB en Descargas, Escritorio y Documentos que no han cambiado en un año, e instaladores en Descargas con más de 90 días. Van a la Papelera de reciclaje, y los archivos sincronizados con OneDrive se marcan, porque al borrarlos desaparecen en todos tus dispositivos.
- 🛡️ **Vale la pena revisar**: programas sin firmar que se inician con Windows o se ejecutan desde AppData o Temp, nombres que ocultan su tipo real (`factura.pdf.exe`, un carácter oculto de derecha a izquierda) y descargas sin firmar. Aparecer en la lista no es un veredicto: **Analizar con Defender** le pregunta a Microsoft Defender por ese archivo concreto.

<img src="docs/screenshots/finders.png" alt="Buscar" width="860">

### Sencillo o Pro
En **🛠️ Configuración → Apariencia y funciones**:

- 🧭 **Modo**: **Sencillo** muestra el Panel, las limpiezas y un lenguaje claro, y oculta las páginas para expertos (Procesos, Red). **Pro** lo muestra todo, incluidos los motores de la GPU, las conexiones y los datos sin procesar. Las instalaciones nuevas empiezan en Sencillo.
- 📡 **Monitores**: desactiva GPU y VRAM por proceso, Carga de IA, Red, Temperaturas o Alertas de estado del disco. Un monitor desactivado nunca se consulta, así que no gasta CPU.

### Para agentes de IA y scripts
- ⌨️ **Comandos sin interfaz** que **no necesitan permisos de administrador**: `rigsweep --disk-report --json`, `rigsweep --disk-clean --safe [--dry-run] --json`, `rigsweep --port 3000 --json` y `rigsweep --free-port --json`, `rigsweep --lan 3000 --json`.
- 🔌 **Servidor MCP**: `rigsweep --mcp` da a Claude Code, Cursor o Codex las herramientas `drive_space`, `disk_report`, `free_disk_space` (una simulación salvo que se le indique lo contrario), `free_port`, `port_owner` y `lan_check` (por qué un teléfono no puede abrir tu servidor de desarrollo; solo lectura), además de `report_cleanup`: cuando el agente quita carpetas que RigSweep le pidió revisar, indica las rutas y RigSweep comprueba que ya no están y cuenta el tamaño que midió. Para Claude Code: `claude mcp add rigsweep -- "C:\Program Files\RigSweep\rigsweep.exe" --mcp`. Claude Desktop: instala `rigsweep-<versión>.mcpb` desde la [última versión](https://github.com/yobotn/rigsweep/releases/latest). También está en el [MCP Registry](https://registry.modelcontextprotocol.io/) como `io.github.yobotn/rigsweep`.
- 🧩 **Skills para agentes**: [`rigsweep`](https://github.com/yobotn/rigsweep/blob/main/skills/rigsweep/SKILL.md) le dice a Claude Code cuándo usar RigSweep (poco espacio en disco, un puerto ocupado, un teléfono que no llega al servidor de desarrollo) y qué se queda en la app; [`free-port`](https://github.com/yobotn/rigsweep/blob/main/skills/free-port/SKILL.md), compartida con Keeprun, hace que pida un puerto libre antes de iniciar un servidor. Copia cada `SKILL.md` a `%USERPROFILE%\.claude\skills\<name>\`.
- 📖 Referencia completa: [rigsweep.com/cli](https://rigsweep.com/cli/).

### Actualizaciones, tú decides
**🛠️ Configuración → 🔄 Actualizaciones** tiene un botón **Buscar ahora** y la opción *Buscar actualizaciones automáticamente* (al iniciar y después una vez al día), que está **desactivada de forma predeterminada**. Cuando sale una versión nueva, aparece un botón en la barra lateral con las novedades. No se instala nada hasta que haces clic en **Instalar y reiniciar**, y solo si la descarga está firmada con la clave de RigSweep. Tus ajustes, copias de seguridad y configuración se conservan. Consulta la [política de privacidad](#-pol%C3%ADtica-de-privacidad) para saber exactamente qué hace una búsqueda.

### 11 idiomas
La interfaz está en **English, Deutsch, Español, Français, Italiano, Português (Brasil), Русский, 日本語, 한국어, 简体中文 y العربية** (se cambia en la barra lateral), igual que el instalador y la extensión de Chrome. Cada idioma usa los términos oficiales de Windows (Administrador de tareas, Servicios, Programador de tareas…) en lugar de una traducción palabra por palabra. ¿Ves algo raro? Abre un issue o un PR sobre `ui/locales/<código>.js` (app), `docs/locales/<código>.js` (sitio web) o `README.<código>.md`.

---

## Antes y después en tu equipo

Instala, abre **📊 Informe de mejora → 📸 Medir ahora**, haz una Limpieza dev y aplica los ajustes seguros, reinicia, vuelve a medir y haz clic en **📋 Copiar como Markdown**. ¡Comparte tus resultados en [Discussions](../../discussions)!

<!-- TODO(maintainer): paste your own "Copy as Markdown" result here once you've run it on your machine. -->

> ℹ️ Los ajustes de servicios surten todo su efecto tras reiniciar. La Limpieza dev y la suspensión de pestañas de Chrome se notan al instante.

---

## Instalación

1. Descarga `RigSweep_x.y.z_x64-setup.exe` desde [**Releases**](../../releases).
2. Ejecútalo. Pide permisos de administrador porque RigSweep gestiona servicios y directivas.
3. El instalador te pregunta si quieres permitir RigSweep en Microsoft Defender (ver abajo). Tú decides.
4. Las versiones posteriores se pueden instalar desde **🛠️ Configuración → 🔄 Actualizaciones** (a partir de la 0.5.0).

O desde PowerShell (descarga el instalador más reciente de Releases, comprueba su SHA-256 y lo ejecuta):

```powershell
irm https://rigsweep.com/install.ps1 | iex
```

O con [Scoop](https://scoop.sh):

```powershell
scoop bucket add yobotn https://github.com/yobotn/scoop-bucket
scoop install yobotn/rigsweep
```

🌐 **Asistente de Chrome:** en RigSweep ve a **🛠️ Configuración → 🌐 Asistente de pestañas para Chrome → Abrir carpeta de la extensión**, y en Chrome: `chrome://extensions` → **Modo desarrollador** → **Cargar descomprimida** → elige esa carpeta.

## Falsos positivos del antivirus

RigSweep es de código abierto pero **aún no tiene firma de código**. Las herramientas que cambian servicios y la configuración de Defender se parecen mucho al malware para la heurística de aprendizaje automático, así que **Microsoft Defender puede eliminar el exe por error**. Nos pasó durante el desarrollo como `Trojan:Win32/Bearfoos.B!ml`, donde `!ml` indica una suposición heurística y no una firma de malware conocido.

Qué hacemos al respecto:
- ❓ **Pregunta en el instalador (opcional):** "¿Permitir RigSweep en Microsoft Defender?" Si respondes Sí, se excluye **solo la carpeta de instalación**, y el desinstalador vuelve a quitar esa exclusión. Las instalaciones silenciosas nunca la añaden.
- 🛠️ **Configuración → 🛡️ Antivirus y falsos positivos:** consulta el estado y añade o quita la exclusión cuando quieras.
- ✍️ **Está prevista la firma de código** con [SignPath Foundation](https://signpath.org) (gratis para proyectos de código abierto). Es la solución de verdad. Consulta la [política de firma de código](#-pol%C3%ADtica-de-firma-de-c%C3%B3digo).

Si ya se eliminó: **Seguridad de Windows → Protección antivirus y contra amenazas → Historial de protección →** elige la entrada de RigSweep → **Acciones → Restaurar**. Hazlo solo con una descarga de la página de Releases de este repositorio o con una compilación que hayas hecho tú. También puedes [notificar el falso positivo a Microsoft](https://www.microsoft.com/wdsi/filesubmission) por tu cuenta.

---

## Compilar desde el código fuente

```powershell
winget install Rustlang.Rustup        # + VS 2022 Build Tools (carga de trabajo C++)
npm install
npm run build                         # -> src-tauri/target/release/rigsweep.exe + bundle/nsis/*-setup.exe
```
Ejecución en desarrollo: `npm run dev` (acepta el UAC; la app se vuelve a iniciar con privilegios elevados).

> 💡 Puede que Defender también ponga en cuarentena tus compilaciones locales recién hechas. Añade la carpeta de tu clon a la lista de *Carpetas dev* de RigSweep (Configuración) y aplica el ajuste **Defender exclusions for dev folders**, o excluye `src-tauri\target` manualmente.

### CLI
| Comando | Efecto |
|---|---|
| `rigsweep.exe` | Interfaz gráfica + área de notificación |
| `rigsweep.exe --apply` | Sin interfaz: comprueba el perfil, vuelve a aplicar los ajustes revertidos y sale (lo usa la tarea de inicio) |
| `rigsweep.exe --apply --tray` | Igual, y después se queda en el área de notificación con el vigilante |
| `rigsweep.exe --restore-all` | Revierte todo a los valores originales guardados |

### Pruebas
```powershell
npm run check                                       # todo lo que comprueba la CI; con -- --fast, sin los tests de Rust
cd src-tauri
cargo test                                          # validez del catálogo, copias de seguridad, capturas, análisis de comandos
cargo test live_status   -- --ignored --nocapture   # solo lectura: estado detectado de cada ajuste
cargo test live_dev_scan -- --ignored --nocapture   # solo lectura: lo que ve la Limpieza dev ahora mismo
```

### Añadir ajustes
Añade una entrada a [`catalog/tweaks.json`](src-tauri/catalog/tweaks.json). Los tipos de acción son `service` (start: disabled|manual), `task` (path), `registry` (HKLM|HKCU, dword|string), `defender_exclusion` y `power_plan`. Los elementos `caution` deben incluir un `warning`. `cargo test` rechaza los servicios protegidos y las entradas mal formadas.

## docker-optimize (herramienta aparte)
No forma parte de la app. [`docker-optimize/`](docker-optimize/) es un script independiente, reversible y de un solo uso que limita la VM WSL2 de Docker Desktop (memoria, CPU, recuperación de RAM, disco disperso) y desactiva extras de Docker Desktop que no necesitas. Nunca elimina contenedores, imágenes ni volúmenes. Consulta su [README](docker-optimize/README.md) (en inglés).

## Dónde se guarda cada cosa
| Qué | Dónde |
|---|---|
| Base de datos (copias de seguridad, historial, capturas) | `%ProgramData%\RigSweep\rigsweep.db` (+ `.bak.1`–`.bak.5`) |
| Tarea de inicio | Programador de tareas → `RigSweep-Reapply` |
| Perfiles exportados | `Documents\RigSweep-profile-*.json` |

¿Vienes de **aiBoost** (el nombre anterior)? Tu base de datos se migra automáticamente en el primer inicio, y la antigua tarea de inicio se reemplaza.

## Política de firma de código

Firma de código gratuita proporcionada por [SignPath.io](https://about.signpath.io/), certificado de [SignPath Foundation](https://signpath.org/).
*(Solicitud en curso: las versiones hasta la v0.3.0 aún **no están firmadas**.)*

- **Compilaciones:** los instaladores de cada versión se compilan desde el código etiquetado con [GitHub Actions](.github/workflows/release.yml) en ejecutores hospedados por GitHub. Solo esas compilaciones se enviarán a firmar.
- **Committers y revisores:** [@yobotn](https://github.com/yobotn)
- **Aprobadores:** [@yobotn](https://github.com/yobotn)

### Política de privacidad
Este programa no transferirá ninguna información a otros sistemas en red a menos que lo solicite expresamente el usuario o la persona que lo instala o lo utiliza. RigSweep puede hacer dos tipos de petición de red, cada una solo después de que la elijas. **Búsqueda de actualizaciones**: cuando pulsas *Buscar ahora* en Configuración o activas *Buscar actualizaciones automáticamente* (desactivado de forma predeterminada). Descarga `latest.json` de los GitHub Releases de este repositorio y no envía nada sobre tu PC; una actualización solo se instala cuando pulsas *Instalar*, y solo si su firma coincide con la clave de firma de RigSweep. **Estadísticas de uso anónimas**: la primera vez que abres RigSweep, un diálogo las explica y te pregunta; no se envía nada hasta que respondes, y *Configuración → Estadísticas anónimas* las desactiva en cualquier momento, lo que además borra lo que envió este PC. Aproximadamente una vez por hora, un informe solo contiene lo que se limpió desde el anterior (hora, tipo y espacio liberado, una entrada por tipo), las apps conocidas más exigentes (como Chrome o VS Code), una vez al día el software de hardware y controladores de una lista fija de fabricantes ([discovery.json](server/discovery.json): ASUS, Dell, HP, NVIDIA, Logitech…) indicando si se está ejecutando y cuánto consume, la RAM y los núcleos, la versión de RigSweep y la compilación de Windows, y un ID de instalación aleatorio. Nunca contiene rutas de archivos, nombres de carpetas o proyectos, nombres de procesos fuera de esas dos listas, nombres de usuario o de PC, ni identificadores de hardware; tu dirección IP solo se usa para saber el país y nunca se guarda. *Ver qué se envía* muestra el informe exacto. La extensión de Chrome hace la misma pregunta en su ventana emergente y, si aceptas, solo envía recuentos por hora (pestañas dormidas y cerradas, pestañas y ventanas abiertas), nunca URLs, títulos ni sitios. Todo lo demás que guarda RigSweep (copias de seguridad, historial, mediciones) se queda en `%ProgramData%\RigSweep` en tu PC. Política completa: [rigsweep.com/privacy](https://rigsweep.com/privacy/).

## Aviso legal

RigSweep modifica servicios de Windows, tareas programadas, directivas del registro y la configuración de Microsoft Defender, y puede finalizar procesos en ejecución. Cada ajuste se guarda y se puede restaurar, y nada ocurre sin tu confirmación, pero **lo usas bajo tu propia responsabilidad**. Se proporciona **"tal cual", sin garantía de ningún tipo** (consulta la [licencia MIT](LICENSE)). Revisa cada cambio antes de aplicarlo, guarda tus propias copias de seguridad y no lo uses en equipos administrados por tu empresa o centro educativo sin la aprobación de su equipo de TI.

RigSweep es un proyecto independiente, **sin relación con** Microsoft, Google, Anthropic, OpenAI ni ninguna otra herramienta que mencione. Todas las marcas comerciales pertenecen a sus propietarios.

## Contribuir
Los issues y los PR son bienvenidos, sobre todo ajustes nuevos (con un nivel de riesgo claro), más stacks de desarrollo y CLI de agentes para la Limpieza dev, y traducciones.

## Licencia
[MIT](LICENSE): gratis para siempre, haz lo que quieras, sin garantía.
