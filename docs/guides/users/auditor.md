<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# Auditor / Persona auditora

> Draft, unreviewed. / Borrador sin revisar. [All guides / Todas las guías](README.md)

## English

You get a copy of the ledger, and ideally of the anchors, under a confidentiality agreement. The ledger holds no report content, but it shows that cases exist and when things happened: treat it as confidential. You need no key.

```bash
nancy ledger verify LEDGER --anchors ANCHORS --ca-file authority-ca.pem
python3 scripts/verify_ledger.py LEDGER      # a second verifier; checks the chain, not anchors
nancy ledger head LEDGER
```
- Get the authority's certificate **yourself**, not from the party you audit.
- Ask for an anchors copy held by someone else. A folder supplied by the host proves less.
- With `--ca-file`, the check passes only if a time-stamp signature was checked, and entries after the line it names are not covered.
- OpenTimestamps proofs need `ots verify` and a Bitcoin node.

**You may conclude** that the entries up to the checked anchor are those that existed at that time. **You may not conclude** that the events happened, who recorded them, that nothing is missing after the anchor, or that any data was destroyed everywhere. [What the ledger proves](../../security/ledger-guarantees.md).

## Español

Usted recibe una copia del registro y, de preferencia, de los anclajes, bajo un acuerdo de confidencialidad. El registro no contiene denuncias, pero muestra que existen casos y cuándo ocurrieron las cosas: trátelo como confidencial. No necesita ninguna clave. Los comandos son los de la sección en inglés.

- Obtenga **por su cuenta** el certificado de la autoridad de sellado, no de la parte auditada.
- Pida una copia de los anclajes guardada por un tercero. Una carpeta entregada por el servidor auditado prueba menos.
- Con `--ca-file`, la verificación pasa solo si se comprobó la firma de algún sello; las entradas posteriores a la que se nombra no quedan cubiertas.
- Las pruebas de OpenTimestamps requieren `ots verify` y un nodo de Bitcoin.

**Puede concluir** que las entradas hasta el anclaje comprobado son las que existían en ese momento. **No puede concluir** que los hechos ocurrieron, quién los anotó, que no falte nada después del anclaje, ni que algún dato se haya destruido en todas partes.
