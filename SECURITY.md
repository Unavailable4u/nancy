# Security policy: how to report a vulnerability

**English first, then Spanish ([Español](#política-de-seguridad-cómo-informar-una-vulnerabilidad)).**

Nancy is meant for use near sensitive cases. Security reports are taken seriously. This is **not** the place to report a privacy harm done to you by a company: Nancy takes no such reports.

## Contact
**Report privately through GitHub:** <https://github.com/Unavailable4u/nancy/security/advisories/new> ("Report a vulnerability"). You need a GitHub account. The report is visible only to you and to the people who maintain the repository.

If that page offers no way to report, open a public issue that says only *"I need a private channel for a security report"*, with **no detail**, and wait for an answer.

There is no security email address and no encryption key yet.

## What to send
- The commit or version (`nancy version`, `git rev-parse HEAD`) and the system.
- What you expected, what happened, and steps to repeat it **with synthetic data**.
- What someone could do with it.
- Whether you plan to publish, and when; and how you want to be credited, if at all.

**Never send real personal data, real report content, real keys or a real ledger.** If you found a real person's data in the repository, report where it is; do not copy or quote it.

## What counts
In scope: anything in this repository that
- lets a reporter be identified or linked to a record;
- exposes key material or record content;
- breaks one of the [red lines](docs/security/red-lines.md);
- makes a check pass when it should fail (ledger, anchors, receipts, shredding, promotion, aggregates, export);
- compromises someone who builds or runs Nancy (build scripts, CI, dependencies as we use them).

Not a vulnerability by itself, though a better answer to one is welcome: limits the project already states, such as entries cut off an unanchored ledger, roles not being authenticated, a plain-file KEK, or shredding not reaching copies ([threat model](docs/security/threat-model.md), [pre-review, open observations](docs/security/pre-review-2026-12-05.md#open-not-fixed)). Problems in GlobaLeaks or other projects go to those projects.

## While you look
Use your own copy and synthetic data. Do not test against a system someone else runs, do not access or keep anyone's data, and do not contact companies or people named in public cases.

This policy makes **no legal promise** about your protection: a statement of that kind needs a lawyer, and none has written one yet.

## What happens next
Targets, not guarantees; the project is very small.

| When | What we aim to do |
|---|---|
| Within 5 working days | Say we have the report |
| Within 15 working days | Say whether we can repeat it, how serious we think it is, and what we plan |
| Critical or high | A fix or a mitigation within 30 days |
| Other | A fix in a later release, or the reason there will be none |
| Up to 90 days after the report | We agree a date with you and publish an advisory; sooner if fixed, and sooner if it is being used |

We credit you if you want to be credited. There is no payment programme. If you hear nothing for 10 working days, open a public issue saying only that you sent a private report on a given date.

If a fault may have exposed a person, the people running the affected installation follow [incident response](docs/operations/incident-response.md).

## Supported versions
Only the latest release and the `main` branch. Nancy is pre-alpha and has had **no independent security review** ([status](docs/security/independent-review.md)).

---

# Política de seguridad: cómo informar una vulnerabilidad

> Traducción hecha por un asistente de IA. **No la ha revisado una persona hablante nativa ni una abogada o un abogado.** Si hay diferencias, vale el texto en inglés.

Nancy está pensada para usarse cerca de casos sensibles. Los informes de seguridad se toman en serio. Este **no** es el lugar para denunciar un daño a la privacidad causado por una empresa: Nancy no recibe esas denuncias.

## Contacto
**Informe en privado a través de GitHub:** <https://github.com/Unavailable4u/nancy/security/advisories/new> («Report a vulnerability»). Necesita una cuenta de GitHub. El informe lo ven solo usted y las personas que mantienen el repositorio.

Si esa página no ofrece una forma de informar, abra una incidencia pública que diga solamente *«Necesito un canal privado para un informe de seguridad»*, **sin ningún detalle**, y espere respuesta.

Todavía no hay una dirección de correo de seguridad ni una clave de cifrado.

## Qué enviar
- La versión o el commit (`nancy version`, `git rev-parse HEAD`) y el sistema.
- Qué esperaba, qué ocurrió y los pasos para repetirlo **con datos sintéticos**.
- Qué podría hacer alguien con la falla.
- Si piensa publicarla y cuándo, y cómo quiere que se le reconozca, si quiere.

**Nunca envíe datos personales reales, contenido de denuncias reales, claves reales ni un registro real.** Si encontró datos de una persona real en el repositorio, indique dónde están; no los copie ni los cite.

## Qué cuenta
Dentro del alcance: todo lo que en este repositorio
- permita identificar a una persona denunciante o vincularla con un registro;
- exponga claves o el contenido de registros;
- rompa una de las [líneas rojas](docs/security/red-lines.md) (en inglés);
- haga que una verificación pase cuando debería fallar;
- comprometa a quien compila u opera Nancy.

No son por sí mismas una vulnerabilidad los límites que el proyecto ya declara: entradas cortadas del final de un registro sin anclar, roles sin autenticación, una clave maestra guardada en un archivo, o que la destrucción de claves no alcance las copias. Los problemas de GlobaLeaks u otros proyectos se informan a esos proyectos.

## Mientras investiga
Use su propia copia y datos sintéticos. No pruebe sistemas que opera otra persona, no acceda a datos ajenos ni los conserve, y no contacte a empresas ni a personas de los casos públicos.

Esta política **no hace ninguna promesa legal** sobre su protección: una declaración así requiere una abogada o un abogado, y todavía nadie la ha redactado.

## Qué pasa después
Son metas, no garantías; el proyecto es muy pequeño.

| Plazo | Qué intentamos hacer |
|---|---|
| En 5 días hábiles | Confirmar que recibimos el informe |
| En 15 días hábiles | Decir si logramos repetir la falla, qué tan grave nos parece y qué haremos |
| Crítica o alta | Una corrección o mitigación en 30 días |
| Otras | Una corrección en una versión posterior, o la razón para no hacerla |
| Hasta 90 días desde el informe | Acordar con usted una fecha y publicar un aviso; antes si ya está corregida o si se está explotando |

Le reconocemos el hallazgo si así lo desea. No hay programa de pagos. Si no recibe respuesta en 10 días hábiles, abra una incidencia pública que diga solamente que envió un informe privado en cierta fecha.

## Versiones con soporte
Solo la última versión publicada y la rama `main`. Nancy es un prototipo inicial y **no ha tenido ninguna revisión de seguridad independiente**.
