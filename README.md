<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/brand/tastir-header-dark.svg">
    <img alt="تسطير (Tastir)" src="docs/assets/brand/tastir-header-light.svg" width="838">
  </picture>
</h1>

**Measure what the eye sees.**

[العربية](#العربية) · [English](#english)

## العربية

تسطير (Tastir) مكتبة مفتوحة المصدر للهندسة البصرية والطباعة الرقمية، مكتوبة بـRust، تعمل في طرفَي التصميم:

- **قبله** تخطّط نظامه الطباعي والهندسي من حبر الخط الفعلي: سلّم الأحجام، والشبكة، والإيقاع، وارتفاع السطر وطوله، والمواءمة بين الكتابتين (ضبط حجم اللاتيني بالنسبة إلى العربي بمطابقة مقياس مسمّى من حبرهما).
- **وبعده** تقيس ما رسمه المتصفح من صفحة HTML، وتفحصه بعقد تصميم يعلنه المصمم، وتثبت الإصلاح بإعادة القياس.

> **حالة الإصدار: 0.1 لم يُنشر بعد.** تبنيها وتبني حزمها على جهازك، فلا حزمة منها على npm ولا PyPI ولا غيرهما. وقد بُنيت حزمها وجُرِّبت على **macOS (arm64)، وLinux (x86_64 وaarch64)، وWindows (x86_64)**. أما دقة القياس مقارنةً برسم المتصفح فقيست على macOS وحده ([التفاصيل](docs/capabilities.md)).

### ما يميّزها

- **تقيس الحبر لا الصندوق.** يوسّط المتصفح صندوق النص داخل الشارة العربية، فينزل حبره عن المنتصف بين 2 و2.7px في [عرض الشرائح](demos/m2-slides/README.md). وتسطير يحسب حبر كل حرف من ملف الخط بعد تشكيل النص.
- **العربية معيار للقبول، وتخضع لمعايير الدقة نفسها التي تخضع لها اللاتينية.** في اختبارات المطابقة، حالات العربية في كل نوع لا تقل عن حالات اللاتينية، واجتازت كلها: 623 من 623.
- **تقول «لا أعرف».** لكل نتيجة حالة من ثلاث: مخالفة، أو مطابقة، أو امتناع عن الحكم مع سببه.
- **لا إصلاح بلا إعادة قياس.** التعديل الذي يحرّك عنصرًا آخر أو يغيّر التفاف النص يُرفض، ويُذكر السبب.
- **جواب واحد أيًّا كانت طريقة الاستعمال:** النواة الأصلية، وwasm32، وخادم MCP، وربط Python، تعطي أجوبة متطابقة بايتًا ببايت في اختبارات المطابقة (953 حالة).

وكل ما فيها من حكم لم يُعايَر على بشر موسوم **تجريبيًّا**: المواءمة بين الكتابتين، وملاءمة ارتفاع السطر المخطَّط للعين، وهامش السماح الافتراضي، وهدف توسيط العربية. **ودقة القواعد على قوالب حقيقية** (الإنذار الكاذب وما يفوتها) **لم تُقَس بعد،** ولا نفع حلقة الفحص للوكلاء. والتفصيل في [مصفوفة القدرات](docs/capabilities.md).

### البدء السريع

تحتاج Rust (ويختار `rustup` النسخة المثبّتة وحده). ولا يحتاج المثالان الأولان متصفحًا.

```bash
cargo build --release --locked -p tastir-cli
export PATH="$PWD/target/release:$PATH"
mkdir -p build
```

**افحص** ملف مشهد زُرعت فيه ثلاثة انحرافات عمدًا:

```bash
tastir check examples/research/drift.scene.json examples/research/template.contract.json > build/findings.json
```

```text
check: 3 violation, 17 pass, 0 abstain
```

**خطّط** عقدًا من مواصفات صفحة ثنائية الكتابة:

```bash
tastir plan demos/mp-intent-to-page/intent.json --profile examples/profiles/ui.profile.json --contract build/contract.json > build/plan.json
```

```text
plan: 20 planned, 0 unplanned; feasibility: 15 feasible, 0 infeasible, 0 abstain
```

**قِس** صفحة وافحصها بذلك العقد. ويحتاج ذلك Node 24.16 أو أحدث. والسطران الأولان يُعدّان المسبار مرة واحدة، وثانيهما ينزّل المتصفح إن لم يكن على جهازك:

```bash
npm --prefix probe ci
node probe/node_modules/playwright-core/cli.js install chromium-headless-shell
tastir measure demos/mp-intent-to-page/page.html --viewport 1280x1100 --out build/scene.json
tastir check build/scene.json build/contract.json > build/page.findings.json
```

```text
check: 0 violation, 11 pass, 0 abstain
```

### التثبيت

| ما تريد | من المصدر | حزمة تبنيها بـ`bash scripts/package.sh` |
|---|---|---|
| سطر الأوامر وخادم MCP | `cargo build --release --locked -p tastir-cli` | أرشيف الملف التنفيذي لمنصتك |
| Python | [بـmaturin](docs/guide/ar/python.md#التثبيت-من-المصدر) | عجلة `tastir` |
| JavaScript (wasm32) | — | [`@tastir/core`](docs/guide/ar/npm-core.md#التثبيت) |
| المسبار | `npm --prefix probe ci` | [`@tastir/probe`](docs/guide/ar/probe.md#الحزمة) |

خطوات بناء الحزم وتثبيتها في [الدليل](docs/guide/ar/README.md#التثبيت-من-الحزم). **ولم يُنشر شيء:** لا تثبّت من npm ولا PyPI حزمةً بهذه الأسماء، فالأسماء لم تُحجز بعد.

### التوثيق

| تريد | افتح |
|---|---|
| دليل الاستعمال، بكل طريقة | [`docs/guide/ar/`](docs/guide/ar/README.md): [سطر الأوامر](docs/guide/ar/cli.md)، و[MCP](docs/guide/ar/mcp.md)، و[Python](docs/guide/ar/python.md)، و[wasm](docs/guide/ar/npm-core.md)، و[المسبار](docs/guide/ar/probe.md)، و[SARIF وسقف الحجم](docs/guide/ar/outputs.md) |
| ما المستقر وما التجريبي | [مصفوفة القدرات](docs/capabilities.md) |
| ما تغيّر في كل إصدار | [`CHANGELOG.md`](CHANGELOG.md) |
| عرض «قبل وبعد» | [`demos/m2-slides/`](demos/m2-slides/README.md) |
| عرض «من مواصفات التصميم إلى الصفحة» | [`demos/mp-intent-to-page/`](demos/mp-intent-to-page/README.md) |
| مهارة للوكلاء | [`integrations/`](integrations/README.md) |
| صيغ البيانات ومخططاتها | [`docs/formats/`](docs/formats/README.md) |
| الهوية والنطاق والمعمار | [`docs/charter.md`](docs/charter.md) |
| خارطة التطوير | [`docs/roadmap.md`](docs/roadmap.md) |
| القرارات المعمارية | [`docs/adr/`](docs/adr/README.md) |
| المصطلحات | [`docs/glossary.md`](docs/glossary.md) |

### للمساهم

**طريقة التطوير:** يطوّر المؤلف المشروع بجلسات من وكلاء الذكاء الاصطناعي يشرف عليها. فإذا ذكرت الوثائق «الجلسة» فهي جلسة عمل لوكيل تتولى مهمة محددة، و«المنسِّقة» هي الجلسة التي توزّع المهام وتراجع عمل الجلسات وتدمجه.

```bash
bash scripts/ci.sh
```

يشغّل فحوص التكامل المستمر محليًّا: التنسيق، وclippy، والاختبارات، وبناء wasm32، والمخططات، والتراخيص.

```text
crates/tastir-core/      النواة: الصيغ والدوال الخالصة، بلا إدخال ولا إخراج
crates/tastir-surface/   ما تشترك فيه طرق الاستعمال
crates/tastir-cli/       الأمر tastir وخادم MCP
crates/tastir-py/        ربط Python
crates/tastir-wasm/      وحدة wasm32
probe/                  المسبار (TypeScript)
conformance/            اختبارات المطابقة وخطوطها
schemas/ · examples/    المخططات المولَّدة والعيّنات
research/               الأرشيف البحثي (أغلبه خارج التتبع)
```

### الترخيص

`MIT OR Apache-2.0`، والاختيار لك: [`LICENSE-MIT`](LICENSE-MIT) أو [`LICENSE-APACHE`](LICENSE-APACHE). وأي مساهمة تُقدَّم عمدًا لإدراجها في تسطير تُرخَّص بالترخيص المزدوج نفسه، ما لم يُنصّ على غير ذلك. وإشعارات الأطراف الثالثة في [`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md). والأرشيف البحثي يضم شيفرات وبيانات لأطراف ثالثة بتراخيصها الأصلية: [`research/README.md`](research/README.md).

---

## English

Tastir is an open library for visual geometry and digital typography, written in Rust. It works at both ends of design:

- **Before**, it plans the typographic and geometric system (type scale, grid, rhythm, line height and length, cross-script harmonization) from the font's actual ink.
- **After**, it measures what the browser drew from an HTML page, checks it against a contract the designer declared, and proves a repair by measuring again.

> **Release status: 0.1 is not published yet.** You build it, and its packages, on your own machine; nothing is on npm, PyPI or any other registry. Its packages have been built and tested on **macOS (arm64), Linux (x86_64 and aarch64) and Windows (x86_64)**. Measurement accuracy against the browser's rendering has been measured on macOS only ([details](docs/capabilities.en.md)).

### What sets it apart

- **It measures ink, not boxes.** The browser centres the text box inside an Arabic badge, and the ink ends up 2 to 2.7px below the middle in the [slide deck demo](demos/m2-slides/README.md#english). Tastir computes the ink of every glyph from the font file after shaping.
- **Arabic is a first-class acceptance case.** In the conformance suite, every kind of case has at least as many Arabic cases as Latin ones, and all of them pass: 623 of 623.
- **It can say "I don't know".** Every finding is a violation, a pass, or an abstention with its reason.
- **No repair without re-measurement.** An edit that moves another element or changes how text wraps is rejected, with the reason.
- **One answer whatever the surface:** the native core, wasm32, the MCP server and the Python binding give byte-identical answers on the conformance suite (953 cases).

Anything that is a judgement not yet calibrated with people is labelled **experimental**: cross-script harmonization, whether the planned line heights look right, the default tolerance, and the centring target for Arabic. **How precise the rules are on real templates** (false alarms and misses) **has not been measured**, nor has whether the check loop helps agents. See the [capability matrix](docs/capabilities.en.md).

### Quick start

You need Rust (`rustup` picks the pinned version). These two examples need no browser.

```bash
cargo build --release --locked -p tastir-cli
export PATH="$PWD/target/release:$PATH"
mkdir -p build
```

**Check** a scene with three deviations planted on purpose:

```bash
tastir check examples/research/drift.scene.json examples/research/template.contract.json > build/findings.json
```

```text
check: 3 violation, 17 pass, 0 abstain
```

**Plan** a contract from the intent of a bilingual page:

```bash
tastir plan demos/mp-intent-to-page/intent.json --profile examples/profiles/ui.profile.json --contract build/contract.json > build/plan.json
```

```text
plan: 20 planned, 0 unplanned; feasibility: 15 feasible, 0 infeasible, 0 abstain
```

**Measure** a page and check it against that contract. This needs Node 24.16 or later. The first two lines set up the probe once; the second downloads the browser if you do not have it:

```bash
npm --prefix probe ci
node probe/node_modules/playwright-core/cli.js install chromium-headless-shell
tastir measure demos/mp-intent-to-page/page.html --viewport 1280x1100 --out build/scene.json
tastir check build/scene.json build/contract.json > build/page.findings.json
```

```text
check: 0 violation, 11 pass, 0 abstain
```

### Install

| What | From source | A package you build with `bash scripts/package.sh` |
|---|---|---|
| Command line and MCP server | `cargo build --release --locked -p tastir-cli` | A binary archive for your platform |
| Python | [With maturin](docs/guide/en/python.md#install-from-source) | The `tastir` wheel |
| JavaScript (wasm32) | — | [`@tastir/core`](docs/guide/en/npm-core.md#install) |
| Probe | `npm --prefix probe ci` | [`@tastir/probe`](docs/guide/en/probe.md#the-package) |

The [guide](docs/guide/en/README.md#install-from-packages) shows how to build and install them. **Nothing is published:** do not install packages with these names from npm or PyPI, as the names are not reserved yet.

### Documentation

| You want | Open |
|---|---|
| The user guide, surface by surface | [`docs/guide/en/`](docs/guide/en/README.md): [command line](docs/guide/en/cli.md), [MCP](docs/guide/en/mcp.md), [Python](docs/guide/en/python.md), [wasm](docs/guide/en/npm-core.md), [probe](docs/guide/en/probe.md), [SARIF and budgets](docs/guide/en/outputs.md) |
| What is stable and what is experimental | [Capability matrix](docs/capabilities.en.md) |
| What changed in each release | [`CHANGELOG.md`](CHANGELOG.md#english) |
| The before-and-after demo | [`demos/m2-slides/`](demos/m2-slides/README.md#english) |
| The intent-to-page demo | [`demos/mp-intent-to-page/`](demos/mp-intent-to-page/README.md#english) |
| An agent skill | [`integrations/`](integrations/README.md#english) |

The design documents ([charter](docs/charter.md), [roadmap](docs/roadmap.md), [data formats](docs/formats/README.md), [decision records](docs/adr/README.md)) are in Arabic.

### Contributing

**How it is developed:** Tastir is developed by AI agent sessions under the author's supervision. Where the documents mention a *session* (الجلسة), it is one agent's working session on a defined task; the *coordinator* (المنسِّقة) is the session that hands out the tasks, reviews the work and merges it.

`bash scripts/ci.sh` runs the CI checks locally: formatting, clippy, tests, the wasm32 build, schemas and licences.

### License

`MIT OR Apache-2.0`, at your option: [`LICENSE-MIT`](LICENSE-MIT) or [`LICENSE-APACHE`](LICENSE-APACHE). Any contribution intentionally submitted for inclusion in Tastir is dual-licensed the same way unless you state otherwise. Third-party notices are in [`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md). The research archive contains third-party code and data under their original licences: [`research/README.md`](research/README.md).
