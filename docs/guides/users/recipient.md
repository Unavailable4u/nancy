<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# Recipient / Persona receptora

> Draft, unreviewed. **Synthetic data only** until the [go-live list](../../operations/README.md#before-any-real-data) is done. / Borrador sin revisar. **Solo datos sintéticos** hasta completar la lista previa al uso real. [All guides / Todas las guías](README.md)

## English

You read reports **in the intake tool**. Nancy never receives a report.

**Rules**
- Never copy a report id, receipt, name, contact or sentence into Nancy, a file, a message or an AI tool.
- If the matter is already public, do not promote the report; code the public case from public sources.
- Do not promote right after reading. Wait, and promote in batches (proposal; the timing risk is not solved).
- Answer the checklist questions honestly. A block is not an obstacle to get around.

**Steps** (a custodian takes part: these commands need the KEK). `$S` stands for `--keystore … --payloads … --kek …`.
```bash
nancy ledger new-case-id
nancy lifecycle transition LEDGER $S --case-id ID --event reported --role recipient
nancy lifecycle transition LEDGER $S --case-id ID --event triaged  --role recipient
nancy promote template                    # the empty form and the allowed values
nancy promote check LEDGER $S --case-id ID --form -    # dry run, writes nothing
nancy promote add   LEDGER $S --case-id ID --form -
```
Give the form on standard input. If you must edit it as a file, use a memory-backed folder (for example `/dev/shm`) and delete it at once: a saved form is a plain copy of the record.

A **flagged** record needs your confirmation for each flag. A **blocked** one needs a logged override and a second person in another role. Details: [ADR-0009](../../decisions/ADR-0009-promotion-gate.md).

## Español

Usted lee las denuncias **en la herramienta de recepción**. Nancy nunca recibe una denuncia.

**Reglas**
- Nunca copie a Nancy, a un archivo, a un mensaje ni a una herramienta de IA un identificador de denuncia, un código de recibo, un nombre, un contacto o una frase.
- Si el asunto ya es público, no promueva la denuncia; codifique el caso público a partir de fuentes públicas.
- No promueva justo después de leer. Espere y promueva por tandas (propuesta; el riesgo de correlación por hora no está resuelto).
- Responda con honestidad la lista de preguntas. Un bloqueo no es un obstáculo para esquivar.

**Pasos** (participa una persona custodia: estas órdenes necesitan la clave maestra). Los comandos son los de la sección en inglés.
1. Crear un identificador de caso al azar.
2. Anotar `reported` y luego `triaged`.
3. Ver el formulario vacío y los valores permitidos (`promote template`).
4. Hacer un ensayo que no escribe nada (`promote check`).
5. Promover (`promote add`).

Entregue el formulario por la entrada estándar. Si tiene que editarlo como archivo, use una carpeta en memoria (por ejemplo `/dev/shm`) y bórrelo de inmediato: un formulario guardado es una copia legible del registro.

Un registro **marcado** requiere su confirmación por cada marca. Uno **bloqueado** requiere una excepción anotada y una segunda persona con otro rol.
