# Lutea

**Measure what the eye sees.**

[العربية](#العربية) · [English](#english)

## العربية

Lutea مكتبة مفتوحة للهندسة البصرية والطباعة الرقمية، مكتوبة بـRust، تعمل في طرفَي التصميم:

- **قبله** تخطّط نظامه الطباعي والهندسي: السلّم، والشبكة، والإيقاع، وارتفاع السطر وطوله، والمواءمة بين الكتابات، من حبر الخط الفعلي.
- **وبعده** تقيس ما رسمه المتصفح من صفحة HTML، وتفحصه بعقد يعلنه المصمم، وتثبت الإصلاح بإعادة القياس.

> **حالة الإصدار: 0.1 لم يُنشر بعد.** المكتبة تُبنى من المصدر، ولا حزمة منها على npm ولا PyPI ولا غيرهما. وقد جُرِّبت على **macOS (arm64) وحده**، ولم تُختبر على Linux ولا Windows.

### ما يميّزها

- **تقيس الحبر لا الصندوق.** يوسّط المتصفح صندوق الشارة العربية، فينزل حبرها عن المنتصف 2 إلى 2.7px في [عرض الشرائح](demos/m2-slides/README.md). وLutea تحسب حبر كل حرف من ملف الخط بعد التشكيل.
- **العربية معيار قبول أول.** في حزمة المطابقة، حالات العربية في كل نوع لا تقل عن اللاتينية، واجتازت كلها: 623 من 623.
- **تقول «لا أعرف».** لكل نتيجة حالة من ثلاث: مخالفة، أو مطابقة، أو امتناع بسببه.
- **لا إصلاح بلا إعادة قياس.** التعديل الذي يحرّك عنصرًا آخر أو يغيّر التفاف النص يُرفض بسببه.
- **جواب واحد من خمسة أسطح:** النواة، وسطر الأوامر، وخادم MCP، وPython، وwasm32، متطابقة بايتًا ببايت على 953 حالة.

وما كان فيها حكمًا لم يُعايَر على بشر موسوم **تجريبيًّا**: المواءمة بين الكتابات، وكفاية ارتفاع السطر جماليًّا، والتسامح الافتراضي، وهدف توسيط العربية. [المصفوفة](docs/capabilities.md).

### البدء السريع

تحتاج Rust (يختار `rustup` النسخة المثبّتة وحده). ولا متصفح لهذين المثالين.

```bash
cargo build --release --locked -p lutea-cli
export PATH="$PWD/target/release:$PATH"
mkdir -p build
```

**افحص** مشهدًا فيه ثلاثة انحرافات زُرعت عمدًا:

```bash
lutea check examples/research/drift.scene.json examples/research/template.contract.json > build/findings.json
```

```text
check: 3 violation, 17 pass, 0 abstain
```

**خطّط** عقدًا من نية صفحة ثنائية الكتابة:

```bash
lutea plan demos/mp-intent-to-page/intent.json --profile examples/profiles/ui.profile.json --contract build/contract.json > build/plan.json
```

```text
plan: 20 planned, 0 unplanned; feasibility: 15 feasible, 0 infeasible, 0 abstain
```

**قِس** صفحة وافحصها بذلك العقد. يحتاج Node 24.16 أو أحدث، و[إعداد المسبار](docs/guide/ar/README.md#التثبيت-من-المصدر):

```bash
npm --prefix probe ci
lutea measure demos/mp-intent-to-page/page.html --viewport 1280x1100 --out build/scene.json
lutea check build/scene.json build/contract.json > build/page.findings.json
```

```text
check: 0 violation, 11 pass, 0 abstain
```

### التثبيت

| ماذا | من المصدر اليوم | من الحزم (بعد النشر) |
|---|---|---|
| سطر الأوامر وخادم MCP | `cargo build --release --locked -p lutea-cli` | أرشيف ثنائي لمنصتك |
| Python | [بـmaturin](docs/guide/ar/python.md#التثبيت-من-المصدر) | `pip install lutea` |
| JavaScript (wasm32) | [وحدة wasm الخام](docs/guide/ar/npm-core.md#من-المصدر-بلا-الحزمة) | `npm install @lutea/core` |
| المسبار | `npm --prefix probe ci` | `npm install @lutea/probe` |

### التوثيق

| تريد | افتح |
|---|---|
| دليل الاستعمال، سطحًا سطحًا | [`docs/guide/ar/`](docs/guide/ar/README.md): [سطر الأوامر](docs/guide/ar/cli.md)، و[MCP](docs/guide/ar/mcp.md)، و[Python](docs/guide/ar/python.md)، و[wasm](docs/guide/ar/npm-core.md)، و[المسبار](docs/guide/ar/probe.md)، و[SARIF والميزانية](docs/guide/ar/outputs.md) |
| ما المستقر وما التجريبي | [مصفوفة القدرات](docs/capabilities.md) |
| عرض «قبل وبعد» | [`demos/m2-slides/`](demos/m2-slides/README.md) |
| عرض «من النية إلى الصفحة» | [`demos/mp-intent-to-page/`](demos/mp-intent-to-page/README.md) |
| مهارة للوكلاء | [`integrations/`](integrations/README.md) |
| صيغ البيانات ومخططاتها | [`docs/formats/`](docs/formats/README.md) |
| الهوية والنطاق والمعمار | [`docs/charter.md`](docs/charter.md) |
| خارطة التطوير | [`docs/roadmap.md`](docs/roadmap.md) |
| القرارات المعمارية | [`docs/adr/`](docs/adr/README.md) |
| المصطلحات | [`docs/glossary.md`](docs/glossary.md) |

### للمساهم

```bash
bash scripts/ci.sh
```

يشغّل فحوص التكامل المستمر محليًّا: التنسيق، وclippy، والاختبارات، وبناء wasm32، والمخططات، والتراخيص.

```text
crates/lutea-core/      النواة: الصيغ والدوال الخالصة، بلا إدخال ولا إخراج
crates/lutea-surface/   ما تشترك فيه الأسطح
crates/lutea-cli/       الأمر lutea وخادم MCP
crates/lutea-py/        ربط Python
crates/lutea-wasm/      وحدة wasm32
probe/                  المسبار (TypeScript)
conformance/            حزمة المطابقة وخطوطها
schemas/ · examples/    المخططات المولَّدة والعيّنات
research/               الأرشيف البحثي (أغلبه خارج التتبع)
```

### الترخيص

`MIT OR Apache-2.0`، والاختيار لك: [`LICENSE-MIT`](LICENSE-MIT) أو [`LICENSE-APACHE`](LICENSE-APACHE). وأي مساهمة تُقدَّم عمدًا لإدراجها في Lutea تُرخَّص بالترخيص المزدوج نفسه، ما لم يُنصّ على غير ذلك. وإشعارات الأطراف الثالثة في [`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md). والأرشيف البحثي يضم شيفرات وبيانات لأطراف ثالثة بتراخيصها الأصلية: [`research/README.md`](research/README.md).

---

## English

Lutea is an open library for visual geometry and digital typography, written in Rust. It works at both ends of design:

- **Before**, it plans the typographic and geometric system (type scale, grid, rhythm, line height and length, cross-script harmonization) from the font's actual ink.
- **After**, it measures what the browser drew from an HTML page, checks it against a contract the designer declared, and proves a repair by measuring again.

> **Release status: 0.1 is not published yet.** You build it from source; nothing is on npm, PyPI or any other registry. It has been run on **macOS (arm64) only**, and has not been tested on Linux or Windows.

### What sets it apart

- **It measures ink, not boxes.** The browser centres the box of an Arabic badge, and its ink ends up 2 to 2.7px below the middle in the [slide deck demo](demos/m2-slides/README.md#english). Lutea computes the ink of every glyph from the font file after shaping.
- **Arabic is a first-class acceptance case.** In the conformance suite, every kind of case has at least as many Arabic cases as Latin ones, and all of them pass: 623 of 623.
- **It can say "I don't know".** Every finding is a violation, a pass, or an abstention with its reason.
- **No repair without re-measurement.** An edit that moves another element or changes how text wraps is rejected, with the reason.
- **One answer from five surfaces:** core, command line, MCP server, Python and wasm32 are byte-identical across 953 cases.

Anything that is a judgement not yet calibrated with people is labelled **experimental**: cross-script harmonization, whether the planned line heights look right, the default tolerance, and the centring target for Arabic. See the [capability matrix](docs/capabilities.en.md).

### Quick start

You need Rust (`rustup` picks the pinned version). These two examples need no browser.

```bash
cargo build --release --locked -p lutea-cli
export PATH="$PWD/target/release:$PATH"
mkdir -p build
```

**Check** a scene with three deviations planted on purpose:

```bash
lutea check examples/research/drift.scene.json examples/research/template.contract.json > build/findings.json
```

```text
check: 3 violation, 17 pass, 0 abstain
```

**Plan** a contract from the intent of a bilingual page:

```bash
lutea plan demos/mp-intent-to-page/intent.json --profile examples/profiles/ui.profile.json --contract build/contract.json > build/plan.json
```

```text
plan: 20 planned, 0 unplanned; feasibility: 15 feasible, 0 infeasible, 0 abstain
```

**Measure** a page and check it against that contract. This needs Node 24.16 or later and the [probe setup](docs/guide/en/README.md#install-from-source):

```bash
npm --prefix probe ci
lutea measure demos/mp-intent-to-page/page.html --viewport 1280x1100 --out build/scene.json
lutea check build/scene.json build/contract.json > build/page.findings.json
```

```text
check: 0 violation, 11 pass, 0 abstain
```

### Install

| What | From source today | From packages (after publication) |
|---|---|---|
| Command line and MCP server | `cargo build --release --locked -p lutea-cli` | A binary archive for your platform |
| Python | [With maturin](docs/guide/en/python.md#install-from-source) | `pip install lutea` |
| JavaScript (wasm32) | [The raw wasm module](docs/guide/en/npm-core.md#from-source-without-the-package) | `npm install @lutea/core` |
| Probe | `npm --prefix probe ci` | `npm install @lutea/probe` |

### Documentation

| You want | Open |
|---|---|
| The user guide, surface by surface | [`docs/guide/en/`](docs/guide/en/README.md): [command line](docs/guide/en/cli.md), [MCP](docs/guide/en/mcp.md), [Python](docs/guide/en/python.md), [wasm](docs/guide/en/npm-core.md), [probe](docs/guide/en/probe.md), [SARIF and budgets](docs/guide/en/outputs.md) |
| What is stable and what is experimental | [Capability matrix](docs/capabilities.en.md) |
| The before-and-after demo | [`demos/m2-slides/`](demos/m2-slides/README.md#english) |
| The intent-to-page demo | [`demos/mp-intent-to-page/`](demos/mp-intent-to-page/README.md#english) |
| An agent skill | [`integrations/`](integrations/README.md#english) |

The design documents ([charter](docs/charter.md), [roadmap](docs/roadmap.md), [data formats](docs/formats/README.md), [decision records](docs/adr/README.md)) are in Arabic.

### Contributing

`bash scripts/ci.sh` runs the CI checks locally: formatting, clippy, tests, the wasm32 build, schemas and licences.

### License

`MIT OR Apache-2.0`, at your option: [`LICENSE-MIT`](LICENSE-MIT) or [`LICENSE-APACHE`](LICENSE-APACHE). Any contribution intentionally submitted for inclusion in Lutea is dual-licensed the same way unless you state otherwise. Third-party notices are in [`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md). The research archive contains third-party code and data under their original licences: [`research/README.md`](research/README.md).
