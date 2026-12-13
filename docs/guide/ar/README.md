# دليل استعمال تسطير (Tastir)

[English](../en/README.md) · العربية

تسطير مكتبة تقيس ما يرسمه المتصفح فعلًا من صفحة HTML، وتفحصه بعقد تصميم يعلنه المصمم. وتخطّط قبل بناء الصفحة نظامها الطباعي والهندسي من مواصفات التصميم. وهذا الدليل يشرح استعمالها بكل طريقة متاحة.

## اختر طريقة الاستعمال

| الطريقة | لمن | تقيس الصفحات؟ | الصفحة |
|---|---|---|---|
| سطر الأوامر `tastir` | للطرفية والسكربتات وخطوط CI | نعم، بالمسبار | [cli.md](cli.md) |
| خادم MCP `tastir mcp` | لوكلاء الذكاء الاصطناعي | نعم، بالمسبار | [mcp.md](mcp.md) |
| Python | لمن يستدعي النواة من Python | تبني بيانات المشهد من قراءة المسبار، ولا تشغّل متصفحًا | [python.md](python.md) |
| npm `@tastir/core` (wasm32) | لـNode والمتصفح | تبني بيانات المشهد من قراءة المسبار، ولا تشغّل متصفحًا | [npm-core.md](npm-core.md) |
| المسبار `@tastir/probe` | يقرأ الصفحة في Chromium | يقرؤها، والنواة تبني من قراءته بيانات المشهد | [probe.md](probe.md) |

ومخرج SARIF وسقف الحجم `--max-bytes` مشتركان بين الطرق كلها: [outputs.md](outputs.md).

## الحلقة في أربعة أسطر

1. **خطّط:** `tastir plan` يحوّل مواصفات التصميم (`intent.json`) إلى عقد، ولكل قيمة فيه بيان اشتقاقها.
2. **ابنِ** الصفحة بقيم العقد.
3. **قِس:** `tastir measure` يرسم الصفحة في Chromium ويكتب ملف المشهد.
4. **افحص:** `tastir check` يحكم على ملف المشهد بالعقد: مخالفة، أو مطابقة، أو امتناع عن الحكم.

وللمخالفة التي يحدّد العقد قيمتها الصحيحة، يعدّل `tastir repair` **نسخة** من الصفحة، ويعيد قياسها، ثم يقبل التعديل أو يرفضه ويذكر السبب.

## المنصات

بُنيت المكتبة وحزمها وجُرِّبت على **macOS (معالج Apple، arm64)، وLinux (x86_64 وaarch64)، وWindows (x86_64)**، بـChromium 159.0.8154.6. ويحتاج الملف التنفيذي وعجلة Python على Linux إلى glibc 2.28 فأحدث، وجُرِّبا على Ubuntu 24.04.

**ودقة القياس مقارنةً برسم المتصفح** فُحصت على المنصات الأربع في 40 نصًّا، ضمن 0.55px. **وما جُرِّب على macOS وحده:** القياس الأوسع للدقة، وبقية اختبارات القبول، وربط خطوط النظام بملفاتها. **ومهلة أدوات MCP على Windows لم تُختبر.** والتفصيل في [مصفوفة القدرات](../../capabilities.md#المنصات).

وأوامر هذا الدليل مكتوبة بصيغة macOS وLinux.

## التثبيت من الحزم

الإصدار 0.2.0 منشور في crates.io وnpm وPyPI، وملفاته التنفيذية على [صفحة الإصدار](https://github.com/iSltanX/tastir/releases/tag/v0.2.0) في GitHub. ثبّت ما تحتاجه:

| لتستعمل | ثبّت | ويلزم |
|---|---|---|
| سطر الأوامر وخادم MCP | `cargo install tastir-cli --locked`، أو [الملف التنفيذي من صفحة الإصدار](#الملف-التنفيذي-من-صفحة-الإصدار) | Rust 1.96 فأحدث، لـcargo |
| النواة لـJavaScript | `npm install @tastir/core` | Node 24.16 فأحدث |
| Python | `pip install tastir` | Python 3.10 فأحدث |
| المسبار، لقياس الصفحات وإصلاحها | `npm install @tastir/probe`، ثم [المتصفح](#المسبار-والمتصفح) | Node 24.16 فأحدث |

- **عجلة Python** لأربع منصات: macOS (arm64)، وLinux (x86_64 وaarch64)، وWindows (x86_64). ولا حزمة مصدر لها (sdist)، فلا تُثبَّت على Mac بمعالج Intel، ولا على Windows بمعالج arm64، ولا على Linux بـmusl. وتعلن 3.10 فأحدث، وجُرِّبت على 3.12 وحده.
- **الملف التنفيذي غير موقّع، ولم توثّقه Apple.**

### الملف التنفيذي من صفحة الإصدار

مثاله لـmacOS (arm64):

```bash
curl -LO https://github.com/iSltanX/tastir/releases/download/v0.2.0/tastir-0.2.0-aarch64-apple-darwin.tar.gz
```

```bash
curl -LO https://github.com/iSltanX/tastir/releases/download/v0.2.0/SHA256SUMS
```

```bash
shasum -a 256 -c SHA256SUMS --ignore-missing
```

```bash
tar -xzf tastir-0.2.0-aarch64-apple-darwin.tar.gz
```

ثم ضع المجلد المفكوك `tastir-0.2.0-aarch64-apple-darwin` في `PATH`، ففيه الملف `tastir`. وللمنصات الأخرى غيّر الهدف في اسم الملف إلى `x86_64-unknown-linux-gnu`، أو `aarch64-unknown-linux-gnu`، أو `x86_64-pc-windows-msvc`. وعلى Linux تتحقق من البصمة بـ`sha256sum -c SHA256SUMS --ignore-missing`.

### المسبار والمتصفح

في مجلد مشروعك:

```bash
npm install @tastir/probe
```

```bash
npx playwright-core install chromium-headless-shell
```

وعلى Linux جديد، لتُثبَّت معه مكتبات النظام التي يحتاجها:

```bash
npx playwright-core install --with-deps chromium-headless-shell
```

ثم يجد `tastir measure` المسبار وحده حين تشغّله من مجلد المشروع أو مجلد تحته: [أين يبحث عنه](cli.md#measure).

## التثبيت من المصدر

**ما تحتاجه:**

| لتستعمل | تحتاج |
|---|---|
| سطر الأوامر وخادم MCP (التحقق من الصحة، والفحص، والتخطيط) | Rust بالنسخة المثبّتة في `rust-toolchain.toml` (1.96.1)، ويختارها `rustup` وحده |
| قياس الصفحات وإصلاحها | ومعه Node 24.16 أو أحدث، وChromium headless shell بناء 1255 |
| Python | ومعه Python 3.10 أو أحدث (جُرِّب 3.12)، وmaturin 1.16.0 |

**سطر الأوامر وخادم MCP:** من جذر المستودع.

```bash
cargo build --release --locked -p tastir-cli
```

ويكون الملف التنفيذي في `target/release/tastir`. وأمثلة هذا الدليل تفترض أنه في `PATH`:

```bash
export PATH="$PWD/target/release:$PATH"
```

**المسبار** (لقياس الصفحات وإصلاحها):

```bash
npm --prefix probe ci
```

```bash
node probe/node_modules/playwright-core/cli.js install chromium-headless-shell
```

الأمر الثاني ينزّل المتصفح الذي يتوقعه المسبار، ولا يلزم إن كان على جهازك.

**Python:** خطواته في [python.md](python.md).

### حزم تبنيها بنفسك

للإصدار 0.2.0 أربع حزم تستطيع أن **تبنيها على جهازك** من المصدر:

```bash
python3.12 -m venv .venv-py
.venv-py/bin/pip install maturin==1.16.0
bash scripts/package.sh
```

والسطران الأولان لبناء عجلة Python. ويحتاج البناء أيضًا Node 24.16 أو أحدث مع npm، واتصالًا بالشبكة. والمخرجات في `target/package/dist/`، ومعها بصماتها في `SHA256SUMS`.

ثم ثبّت ما تحتاجه من مجلد مشروعك، وضع مسار المستودع مكان `/path/to/tastir`. واسما ملفَّي Python وسطر الأوامر في الجدول لـmacOS، وتجد اسميهما لمنصتك في `target/package/dist/`:

| الحزمة | التثبيت |
|---|---|
| النواة لـJavaScript | `npm install /path/to/tastir/target/package/dist/tastir-core-0.2.0.tgz` |
| المسبار | `npm install /path/to/tastir/target/package/dist/tastir-probe-0.2.0.tgz` |
| Python | `pip install /path/to/tastir/target/package/dist/tastir-0.2.0-cp310-abi3-macosx_11_0_arm64.whl` |
| سطر الأوامر | `tar -xzf /path/to/tastir/target/package/dist/tastir-0.2.0-aarch64-apple-darwin.tar.gz`، ثم ضع المجلد المفكوك في `PATH` |

## أين التفاصيل

- [صيغ البيانات ومخططاتها](../../formats/README.md): بيانات المشهد، والعقد، والنتائج، ومواصفات التصميم، وتقرير التخطيط.
- [مصفوفة القدرات](../../capabilities.md): ما المستقر، وما التجريبي، وما ليس في 0.2.
- [المسرد](../../glossary.md): مصطلحات تسطير بالعربية، ومقابلها الإنجليزي، ومعرّفها في الشيفرة.
