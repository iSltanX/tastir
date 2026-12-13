<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/brand/tastir-header-dark.svg">
    <img alt="تسطير (Tastir)" src="docs/assets/brand/tastir-header-light.svg" width="838">
  </picture>
</h1>

<p align="center" dir="rtl"><b>خطّط الصفحة، ثم قِس ما رسمه المتصفح.</b></p>
<p align="center"><b>Plan the page, then measure what the browser drew.</b></p>

<p align="center">
  <a href="https://crates.io/crates/tastir-cli"><img alt="crates.io" src="https://img.shields.io/crates/v/tastir-cli?style=flat-square&label=crates.io&labelColor=0f0f0f&color=555555"></a>
  <a href="https://www.npmjs.com/package/@tastir/core"><img alt="npm" src="https://img.shields.io/npm/v/%40tastir%2Fcore?style=flat-square&label=npm&labelColor=0f0f0f&color=555555"></a>
  <a href="https://pypi.org/project/tastir/"><img alt="PyPI" src="https://img.shields.io/pypi/v/tastir?style=flat-square&label=PyPI&labelColor=0f0f0f&color=555555"></a>
  <a href="#الترخيص"><img alt="MIT OR Apache-2.0" src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-555555?style=flat-square&labelColor=0f0f0f"></a>
</p>

<p align="center"><a href="#العربية">العربية</a> · <a href="#english">English</a></p>

<div dir="rtl">

## العربية

تسطير (Tastir) مكتبة مفتوحة المصدر للهندسة البصرية والطباعة الرقمية، مكتوبة بـRust، تعمل في طرفَي التصميم:

- **قبله** تخطّط نظامه الطباعي والهندسي من حبر الخط الفعلي: سلّم الأحجام، والشبكة، والإيقاع، وارتفاع السطر وطوله، والمواءمة بين الكتابتين (ضبط حجم اللاتيني بالنسبة إلى العربي بمطابقة مقياس مسمّى من حبرهما).
- **وبعده** تقيس ما رسمه المتصفح من صفحة HTML، وتفحصه بعقد تصميم يعلنه المصمم، وتثبت الإصلاح بإعادة القياس.

<p align="center"><img src="docs/assets/readme/ink-not-box.png" width="660" alt="شارة عربية مكبّرة مرتين. في الأولى خط منتصف الحبر أدنى من خط منتصف الصندوق بـ2.64px، وفي الثانية يتطابق الخطان: 0.00px."></p>

شارة من [عرض الشرائح](demos/m2-slides/README.md) كما رسمها Chromium، مكبّرة ثلاث مرات. الخط المتقطّع منتصف صندوق الشارة، والمصمت منتصف حبر نصها، والخطان من أرقام ملف المشهد الذي كتبه `tastir measure`. **فوق:** الحبر أدنى من المنتصف بـ2.64px، والصندوق في موضعه. **تحت:** بعد إصلاح قبله `tastir repair` لأنه لم يحرّك غير الشارة، وأثبتته إعادة القياس.

### ما يميّزها

- **تقيس الحبر لا الصندوق.** يوسّط المتصفح صندوق النص داخل الشارة العربية، فينزل حبره عن المنتصف بين 2 و2.7px في عرض الشرائح. وتسطير يحسب حبر كل حرف من ملف الخط بعد تشكيل النص.
- **العربية معيار للقبول، وتخضع لمعايير الدقة نفسها التي تخضع لها اللاتينية.** في اختبارات المطابقة، حالات العربية في كل نوع لا تقل عن حالات اللاتينية، واجتازت كلها: 664 من 664.
- **تقول «لا أعرف».** لكل نتيجة حالة من ثلاث: مخالفة، أو مطابقة، أو امتناع عن الحكم مع سببه.
- **لا إصلاح بلا إعادة قياس.** التعديل الذي يحرّك عنصرًا آخر أو يغيّر التفاف النص يُرفض، ويُذكر السبب.
- **جواب واحد أيًّا كانت طريقة الاستعمال:** النواة الأصلية، وwasm32، وخادم MCP، وربط Python، تعطي أجوبة متطابقة بايتًا ببايت في اختبارات المطابقة (1043 حالة).

### التثبيت

**Homebrew (macOS، Apple Silicon):** لتثبيت أداة سطر الأوامر وخادم MCP.

<div dir="ltr">

```bash
brew install isltanx/tap/tastir
```

</div>

**سطر الأوامر وخادم MCP،** ويبنيه `cargo` بـRust 1.96 فأحدث، أو [نزّل الملف التنفيذي](#تنزيل-الملف-التنفيذي):

<div dir="ltr">

```bash
cargo install tastir-cli --locked
```

</div>

**ربط Python،** بـPython 3.10 فأحدث. يفحص، ويتثبّت من التعديل، ويخطّط، ويحوّل قراءة المسبار إلى بيانات المشهد:

<div dir="ltr">

```bash
pip install tastir
```

</div>

**النواة لـJavaScript،** مبنيّةً إلى wasm32، في Node 24.16 فأحدث وفي المتصفح. وتقدّم ما يقدّمه ربط Python:

<div dir="ltr">

```bash
npm install @tastir/core
```

</div>

**المسبار،** لقياس الصفحات وإصلاحها، بـNode 24.16 فأحدث. يقرأ الصفحة في Chromium، والسطر الثاني ينزّل المتصفح الذي يتوقعه:

<div dir="ltr">

```bash
npm install @tastir/probe
npx playwright-core install chromium-headless-shell
```

</div>

**مكتبة Rust،** للنواة: الصيغ والدوال الخالصة، بلا إدخال ولا إخراج:

<div dir="ltr">

```bash
cargo add tastir-core
```

</div>

عجلة Python والملف التنفيذي مبنيّان لـmacOS (arm64)، وLinux (x86_64 وaarch64، بـglibc 2.28 فأحدث)، وWindows (x86_64). ولا تُثبَّت العجلة على غيرها، فليس لها نسخة مصدرية. والخطوات كاملة في [الدليل](docs/guide/ar/README.md).

#### تنزيل الملف التنفيذي

<details>
<summary>من <a href="https://github.com/iSltanX/tastir/releases/tag/v0.2.0">صفحة الإصدار</a>، مع التحقق من البصمة</summary>

اسم الملف لـmacOS (arm64). والأهداف الأخرى: `x86_64-unknown-linux-gnu`، و`aarch64-unknown-linux-gnu`، و`x86_64-pc-windows-msvc`.

<div dir="ltr">

```bash
curl -LO https://github.com/iSltanX/tastir/releases/download/v0.2.0/tastir-0.2.0-aarch64-apple-darwin.tar.gz
curl -LO https://github.com/iSltanX/tastir/releases/download/v0.2.0/SHA256SUMS
shasum -a 256 -c SHA256SUMS --ignore-missing
tar -xzf tastir-0.2.0-aarch64-apple-darwin.tar.gz
```

</div>

ثم ضع `tastir-0.2.0-aarch64-apple-darwin/tastir` في `PATH`. وعلى Linux تتحقق البصمة بـ`sha256sum -c SHA256SUMS --ignore-missing`. **والملف التنفيذي غير موقّع، ولم توثّقه Apple.**

</details>

### البدء السريع

بعد تثبيت `tastir`، انسخ المستودع لتجرّب على أمثلته. ولا يحتاج المثالان الأولان متصفحًا.

<div dir="ltr">

```bash
git clone https://github.com/iSltanX/tastir
cd tastir
mkdir -p build
```

</div>

**افحص** ملف مشهد زُرعت فيه ثلاثة انحرافات عمدًا:

<div dir="ltr">

```bash
tastir check examples/research/drift.scene.json examples/research/template.contract.json > build/findings.json
```

```text
check: 3 violation, 17 pass, 0 abstain
```

</div>

**خطّط** عقدًا من مواصفات صفحة ثنائية الكتابة:

<div dir="ltr">

```bash
tastir plan demos/mp-intent-to-page/intent.json --profile examples/profiles/ui.profile.json --contract build/contract.json > build/plan.json
```

```text
plan: 20 planned, 0 unplanned; feasibility: 15 feasible, 0 infeasible, 0 abstain
```

</div>

**قِس** صفحة وافحصها بذلك العقد. ويحتاج ذلك Node 24.16 أو أحدث. والسطران الأولان يُعدّان المسبار مرة واحدة، وثانيهما ينزّل المتصفح إن لم يكن على جهازك:

<div dir="ltr">

```bash
npm --prefix probe ci
node probe/node_modules/playwright-core/cli.js install chromium-headless-shell
tastir measure demos/mp-intent-to-page/page.html --viewport 1280x1100 --out build/scene.json
tastir check build/scene.json build/contract.json > build/page.findings.json
```

```text
check: 0 violation, 11 pass, 0 abstain
```

</div>

### للوكلاء: خادم MCP

أضفه إلى إعداد عميل MCP:

<div dir="ltr">

```json
{ "mcpServers": { "tastir": { "command": "tastir", "args": ["mcp"] } } }
```

</div>

وإن لم يجده عميلك، فاكتب المسار المطلق للملف التنفيذي. ويتيح الخادم للوكيل ست أدوات: `validate` و`plan` و`check` و`measure` و`repair` و`verify`. والقياس والإصلاح يحتاجان المسبار، ويجده الخادم في `node_modules` مجلد عمله أو ما فوقه، أو على `PATH` إن ثبّتّه عامًّا (`npm install -g @tastir/probe`). والتفاصيل في [دليل MCP](docs/guide/ar/mcp.md)، وللوكيل الذي يقرأ المهارات [مهارة تسطير](integrations/agent-skill/tastir/SKILL.md).

### حدود الإصدار 0.2

- **ما لم يُعايَر على بشر موسوم تجريبيًّا:** المواءمة بين الكتابتين، وملاءمة ارتفاع السطر المخطَّط للعين، وهامش السماح الافتراضي، وهدف توسيط العربية. فلا هدف افتراضيًّا لتوسيط العربية ولا لمواءمة اللاتيني معها: تعلنه أنت.
- **دقة القواعد على قوالب حقيقية** (الإنذار الكاذب وما يفوتها) **لم تُقَس بعد،** ولا نفع حلقة الفحص للوكلاء.
- **دقة القياس مقارنةً برسم المتصفح** فُحصت على المنصات الأربع في 40 نصًّا، وأقصى خطأ 0.55px. أما القياس الأوسع، على أزرار الاختبار و301 صفحة، فعلى macOS وحده.
- **قياس الصفحات وإصلاحها** من سطر الأوامر وخادم MCP، ويحتاجان فوق الملف التنفيذي Node 24.16 أو أحدث، والمسبار، وChromium. أما ربط Python و<code dir="ltr">@tastir/core</code> فيحوّلان قراءة المسبار إلى بيانات المشهد، ولا يشغّلان متصفحًا.
- **الإصلاح** تعديل CSS موضعي في HTML وحده، ولا يحدث إلا بطلبك.

والتفصيل في [مصفوفة القدرات](docs/capabilities.md).

### التوثيق

| تريد | افتح |
|---|---|
| دليل الاستعمال، بكل طريقة | [`docs/guide/ar`](docs/guide/ar/README.md): [سطر الأوامر](docs/guide/ar/cli.md)، و[MCP](docs/guide/ar/mcp.md)، و[Python](docs/guide/ar/python.md)، و[wasm](docs/guide/ar/npm-core.md)، و[المسبار](docs/guide/ar/probe.md)، و[SARIF وسقف الحجم](docs/guide/ar/outputs.md) |
| ما المستقر وما التجريبي | [مصفوفة القدرات](docs/capabilities.md) |
| ما تغيّر في كل إصدار | [`CHANGELOG.md`](CHANGELOG.md) |
| أمثلة تعمل من الحزم | [`examples`](examples/README.md) |
| عرض «قبل وبعد» | [`demos/m2-slides`](demos/m2-slides/README.md) |
| عرض «من مواصفات التصميم إلى الصفحة» | [`demos/mp-intent-to-page`](demos/mp-intent-to-page/README.md) |
| مهارة للوكلاء | [`integrations`](integrations/README.md) |
| صيغ البيانات ومخططاتها | [`docs/formats`](docs/formats/README.md) |
| الهوية والنطاق والمعمار | [`docs/charter.md`](docs/charter.md) |
| خارطة التطوير | [`docs/roadmap.md`](docs/roadmap.md) |
| القرارات المعمارية | [`docs/adr`](docs/adr/README.md) |
| المصطلحات | [`docs/glossary.md`](docs/glossary.md) |

### للمساهم

**طريقة التطوير:** يطوّر المؤلف المشروع بجلسات من وكلاء الذكاء الاصطناعي يشرف عليها. فإذا ذكرت الوثائق «الجلسة» فهي جلسة عمل لوكيل تتولى مهمة محددة، و«المنسِّقة» هي الجلسة التي توزّع المهام وتراجع عمل الجلسات وتدمجه.

ودليل المساهمة في [`CONTRIBUTING.md`](CONTRIBUTING.md)، والإبلاغ عن ثغرة أمنية في [`SECURITY.md`](SECURITY.md).

<div dir="ltr">

```bash
bash scripts/ci.sh
```

</div>

يشغّل فحوص التكامل المستمر محليًّا: التنسيق، وclippy، والاختبارات، وبناء wasm32، والمخططات، والتراخيص.

| المجلد | ما فيه |
|---|---|
| `crates/tastir-core` | النواة: الصيغ والدوال الخالصة، بلا إدخال ولا إخراج |
| `crates/tastir-surface` | ما تشترك فيه طرق الاستعمال |
| `crates/tastir-cli` | الأمر `tastir` وخادم MCP |
| `crates/tastir-py` | ربط Python |
| `crates/tastir-wasm` | وحدة wasm32 |
| `probe` | المسبار (TypeScript) |
| `conformance` | اختبارات المطابقة وخطوطها |
| `schemas` · `examples` | المخططات المولَّدة والعيّنات |
| `research` | الأرشيف البحثي (أغلبه خارج التتبع) |

### الترخيص

الترخيص مزدوج: `MIT OR Apache-2.0`، والاختيار لك: [`LICENSE-MIT`](LICENSE-MIT) أو [`LICENSE-APACHE`](LICENSE-APACHE). وأي مساهمة تُقدَّم عمدًا لإدراجها في تسطير تُرخَّص بالترخيص المزدوج نفسه، ما لم يُنصّ على غير ذلك. وإشعارات الأطراف الثالثة في [`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md). والأرشيف البحثي يضم شيفرات وبيانات لأطراف ثالثة بتراخيصها الأصلية: [`research/README.md`](research/README.md).

</div>

---

## English

Tastir is an open-source library for visual geometry and digital typography, written in Rust. It works at both ends of design:

- **Before**, it plans the typographic and geometric system from the font's actual ink: type scale, grid, rhythm, line height and length, and cross-script harmonization (sizing the Latin text relative to the Arabic by matching a named measure of their ink).
- **After**, it measures what the browser drew from an HTML page, checks it against a contract the designer declared, and proves a repair by measuring again.

<p align="center"><img src="docs/assets/readme/ink-not-box.png" width="660" alt="An Arabic badge, magnified, shown twice. In the first, the line through the middle of the ink sits 2.64px below the line through the middle of the box; in the second, the two lines meet: 0.00px."></p>

A badge from the [slide deck demo](demos/m2-slides/README.md#english) as Chromium drew it, magnified three times. The dashed line is the middle of the badge's box, the solid line the middle of its text's ink; both come from the numbers in the scene `tastir measure` wrote. **Top:** the ink sits 2.64px below the middle, with the box where it should be. **Bottom:** after a repair `tastir repair` accepted because it moved nothing but the badge, proven by measuring again.

### What sets it apart

- **It measures ink, not boxes.** The browser centres the text box inside an Arabic badge, and the ink ends up 2 to 2.7px below the middle in the slide deck demo. Tastir computes the ink of every glyph from the font file after shaping.
- **Arabic is an acceptance criterion, held to the same accuracy standards as Latin.** In the conformance suite, every kind of case has at least as many Arabic cases as Latin ones, and all of them pass: 664 of 664.
- **It can say "I don't know".** Every finding is a violation, a pass, or an abstention with its reason.
- **No repair without re-measurement.** An edit that moves another element or changes how text wraps is rejected, with the reason.
- **One answer whatever the surface:** the native core, wasm32, the MCP server and the Python binding give byte-identical answers on the conformance suite (1043 cases).

### Install

**Homebrew (macOS, Apple Silicon):** installs the CLI and MCP server.

```bash
brew install isltanx/tap/tastir
```

**Command line and MCP server.** `cargo` builds it with Rust 1.96 or later, or [download the binary](#download-the-binary):

```bash
cargo install tastir-cli --locked
```

**Python,** 3.10 or later. Checks, verifies an edit, plans, and turns a probe fragment into a scene:

```bash
pip install tastir
```

**JavaScript,** through the core compiled to wasm32, in Node 24.16 or later and in the browser. It does what the Python package does:

```bash
npm install @tastir/core
```

**The probe,** for measuring and repairing pages, with Node 24.16 or later. It reads the page in Chromium; the second line downloads the browser it expects:

```bash
npm install @tastir/probe
npx playwright-core install chromium-headless-shell
```

**Rust library,** for the core: formats and pure functions, no I/O:

```bash
cargo add tastir-core
```

The Python wheel and the binary are built for macOS (arm64), Linux (x86_64 and aarch64, glibc 2.28 or later) and Windows (x86_64). There is no source distribution, so the wheel installs nowhere else. The [guide](docs/guide/en/README.md) has every step.

#### Download the binary

<details>
<summary>From the <a href="https://github.com/iSltanX/tastir/releases/tag/v0.2.0">release page</a>, checking its checksum</summary>

The file name is for macOS (arm64). The other targets are `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu` and `x86_64-pc-windows-msvc`.

```bash
curl -LO https://github.com/iSltanX/tastir/releases/download/v0.2.0/tastir-0.2.0-aarch64-apple-darwin.tar.gz
curl -LO https://github.com/iSltanX/tastir/releases/download/v0.2.0/SHA256SUMS
shasum -a 256 -c SHA256SUMS --ignore-missing
tar -xzf tastir-0.2.0-aarch64-apple-darwin.tar.gz
```

Then put `tastir-0.2.0-aarch64-apple-darwin/tastir` on your `PATH`. On Linux, check the checksum with `sha256sum -c SHA256SUMS --ignore-missing`. **The binary is neither code-signed nor notarized.**

</details>

### Quick start

Once `tastir` is installed, clone the repository to try it on its examples. The first two need no browser.

```bash
git clone https://github.com/iSltanX/tastir
cd tastir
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

### For agents: the MCP server

Add it to your MCP client's configuration:

```json
{ "mcpServers": { "tastir": { "command": "tastir", "args": ["mcp"] } } }
```

If your client cannot find it, give the binary's absolute path. The server gives an agent six tools: `validate`, `plan`, `check`, `measure`, `repair` and `verify`. Measuring and repairing need the probe, which the server finds in the `node_modules` of its working directory or above, or on `PATH` if you installed it globally (`npm install -g @tastir/probe`). See the [MCP guide](docs/guide/en/mcp.md), and for agents that read skills, the [Tastir skill](integrations/agent-skill/tastir/SKILL.md).

### Limits of 0.2

- **Anything not yet calibrated with people is labelled experimental:** cross-script harmonization, whether the planned line heights look right, the default tolerance, and the centring target for Arabic. There is no default target for centring Arabic or for harmonizing Latin with it: you declare it.
- **How precise the rules are on real templates** (false alarms and misses) **has not been measured,** nor has whether the check loop helps agents.
- **Measurement accuracy against the browser's rendering** has been checked on all four platforms for 40 texts, within 0.55px. The wider measurements, on the test buttons and on 301 pages, were made on macOS only.
- **Measuring and repairing pages** is for the command line and the MCP server, and needs, besides the binary, Node 24.16 or later, the probe and Chromium. Python and `@tastir/core` turn a probe fragment into a scene, and run no browser.
- **Repair** makes local CSS edits in HTML only, and only when you ask.

The [capability matrix](docs/capabilities.en.md) has the details.

### Documentation

| You want | Open |
|---|---|
| The user guide, surface by surface | [`docs/guide/en/`](docs/guide/en/README.md): [command line](docs/guide/en/cli.md), [MCP](docs/guide/en/mcp.md), [Python](docs/guide/en/python.md), [wasm](docs/guide/en/npm-core.md), [probe](docs/guide/en/probe.md), [SARIF and output budgets](docs/guide/en/outputs.md) |
| What is stable and what is experimental | [Capability matrix](docs/capabilities.en.md) |
| What changed in each release | [`CHANGELOG.md`](CHANGELOG.md#english) |
| Examples that run from the packages | [`examples/`](examples/README.md#english) |
| The before-and-after demo | [`demos/m2-slides/`](demos/m2-slides/README.md#english) |
| The intent-to-page demo | [`demos/mp-intent-to-page/`](demos/mp-intent-to-page/README.md#english) |
| An agent skill | [`integrations/`](integrations/README.md#english) |

The design documents ([charter](docs/charter.md), [roadmap](docs/roadmap.md), [data formats](docs/formats/README.md), [decision records](docs/adr/README.md), [glossary](docs/glossary.md)) are in Arabic.

### Contributing

**How it is developed:** the author develops Tastir through AI agent sessions and supervises them. Where the documents mention a *session* (الجلسة), it is one agent's working session on a defined task; the *coordinator* (المنسِّقة) is the session that hands out the tasks, reviews the work and merges it.

See [`CONTRIBUTING.md`](CONTRIBUTING.md#english) to contribute, and [`SECURITY.md`](SECURITY.md#english) to report a vulnerability.

```bash
bash scripts/ci.sh
```

This runs the CI checks locally: formatting, clippy, tests, the wasm32 build, schemas and licences.

| Directory | What is in it |
|---|---|
| `crates/tastir-core` | The core: formats and pure functions, no I/O |
| `crates/tastir-surface` | What the surfaces share |
| `crates/tastir-cli` | The `tastir` command and the MCP server |
| `crates/tastir-py` | The Python binding |
| `crates/tastir-wasm` | The wasm32 module |
| `probe` | The probe (TypeScript) |
| `conformance` | The conformance suite and its fonts |
| `schemas` · `examples` | Generated schemas and samples |
| `research` | The research archive (mostly untracked) |

### License

`MIT OR Apache-2.0`, at your option: [`LICENSE-MIT`](LICENSE-MIT) or [`LICENSE-APACHE`](LICENSE-APACHE). Any contribution intentionally submitted for inclusion in Tastir is dual-licensed the same way unless you state otherwise. Third-party notices are in [`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md). The research archive contains third-party code and data under their original licences: [`research/README.md`](research/README.md).
