---
title: "Preguntas frecuentes"
description: "Respuestas sobre Ferrocast: precio, instalación, permisos, privacidad, Ask AI, planes de ChatGPT y Claude, Raycast, conversión y qué falta hoy."
sidebar:
  order: 4
---
## General

### ¿Cómo lo abro?
Pulsa <kbd>⌥</kbd> <kbd>Space</kbd> desde cualquier app. Puedes cambiar el atajo en los ajustes.

### ¿Es gratis?
Sí. Licencia MIT, sin cuenta y sin nivel Pro.

### ¿Funcionará en mi Mac?
El DMG/zip funciona en Macs Apple Silicon e Intel (una única descarga universal; Intel no está probado en hardware real). Homebrew compila desde el código fuente para la arquitectura de tu Mac.

### ¿Necesito ser desarrollador para instalarlo?
No, pero tienes que abrir Terminal una vez y pegar cuatro líneas. Homebrew hace el resto y compila durante unos minutos. Consulta [Instalar](/es/docs/getting-started/install/).

### ¿Por qué pide acceso de Accesibilidad?
Porque mover ventanas, pegar por ti y expandir snippets lo necesitan. La búsqueda, la calculadora y la IA funcionan sin él. Una pantalla de bienvenida te guía.

### ¿Mi historial del portapapeles es privado?
Se queda en tu Mac salvo que actives [Sincronizar con iCloud](/es/docs/launcher/sync/) (desactivado por defecto), que lo copia a tu iCloud Drive para tus otros Macs. Está en un archivo JSON en Application Support, y lo que se copia desde un gestor de contraseñas como 1Password se ignora a propósito.

### ¿Qué falta hoy?
Una tienda de extensiones propia, Search Menu Bar Items y contexto de IA desde la selección o la pantalla. Las [extensiones de Raycast](/es/docs/launcher/raycast-extensions/) son solo las que ya instalaste con Raycast, y no todas sus partes. La [sincronización entre Macs](/es/docs/launcher/sync/) es opcional por iCloud Drive.

## IA y migración

### ¿Ask AI envía mi texto a la nube?
Solo si tú lo indicas. De fábrica habla con Ollama en tu propio Mac. Apúntalo a LM Studio, OpenAI, la API de Anthropic, OpenCode Go o DeepSeek si lo prefieres; cada clave va a su propio elemento del Keychain.

### ¿Puedo usar mi suscripción de ChatGPT o de Claude?
Sí, con matices que la app explica. Claude: si Claude Code está instalado y con sesión iniciada, Ferrocast lo usa como proveedor, porque es la herramienta de Anthropic. ChatGPT: Ferrocast puede iniciar sesión con tu cuenta como hace la CLI Codex de OpenAI; funciona, pero OpenAI no ha respaldado que apps de terceros lo hagan, por lo que la vía recomendada es la API con clave. Consulta [Ask AI](/es/docs/launcher/ask-ai/).

### Vengo de Raycast. ¿Funcionará lo mío?
Tus Script Commands funcionan tal cual y los snippets se importan desde una exportación JSON. Los quicklinks los recreas en un minuto. Consulta [Migrar desde Raycast](/es/docs/getting-started/migrating-from-raycast/).

## Conversión de archivos

### ¿Las conversiones son realmente locales?
Sí. No se sube nada. Las conversiones se ejecutan en tu Mac y usan primero las herramientas que incluye macOS. ffmpeg, LibreOffice, cwebp, unrar y Ghostscript son opcionales y solo se usan si están instaladas; la [referencia de conversiones](/es/docs/files/conversions/) indica qué pares necesitan una.

### ¿Qué puede convertir?
Hay 46 formatos de entrada y 275 pares de conversión en imágenes, audio, vídeo, PDF, documentos, presentaciones, hojas de cálculo, subtítulos y archivos comprimidos.

### ¿Sobrescribe mis archivos?
No. El resultado se escribe junto al original con el mismo nombre y la nueva extensión. Si ese nombre está ocupado añade 2, 3 y así sucesivamente.

### ¿Puedo pulsar Intro sobre un archivo en Finder?
Sí, como ajuste opcional. En Ajustes > General activa «Enter on Finder selection» (desactivado por defecto, necesita Accesibilidad) y al pulsar Intro sobre archivos seleccionados en Finder se abre la rueda de conversión en lugar de renombrar. El comando Convert Finder Selection también funciona, y Option-Intro sobre un resultado de archivo en el lanzador hace lo mismo.

## Relacionado

- [Solución de problemas](/es/docs/reference/troubleshooting/)
