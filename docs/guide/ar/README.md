# دليل استعمال تسطير (Tastir)

[English](../en/README.md) · العربية

تسطير مكتبة تقيس ما يرسمه المتصفح فعلًا من صفحة HTML، وتفحصه بعقد يعلنه المصمم، وتخطّط نظامًا طباعيًّا وهندسيًّا من النية قبل بناء الصفحة. وهذا الدليل يشرح كيف تُستعمل من كل سطح.

> **الإصدار 0.1 لم يُنشر بعد.** التثبيت اليوم من المصدر. وأوامر التثبيت من الحزم أدناه معلَّمة «بعد النشر»، ولا تعمل الآن.

## اختر السطح

| السطح | لمن | يقيس الصفحات؟ | الصفحة |
|---|---|---|---|
| سطر الأوامر `tastir` | للطرفية والسكربتات وخطوط CI | نعم، بالمسبار | [cli.md](cli.md) |
| خادم MCP `tastir mcp` | لوكلاء الذكاء الاصطناعي | نعم، بالمسبار | [mcp.md](mcp.md) |
| Python | لمن يستدعي النواة من Python | لا. يفحص مشهدًا مقيسًا ويخطّط | [python.md](python.md) |
| npm `@tastir/core` (wasm32) | لـNode والمتصفح | لا | [npm-core.md](npm-core.md) |
| المسبار `@tastir/probe` | يقرأ الصفحة في Chromium | يقرؤها، والنواة تبني منها المشهد | [probe.md](probe.md) |

ومخرجا SARIF وميزانية الحجم `--max-bytes` مشتركان بين الأسطح: [outputs.md](outputs.md).

## الحلقة في أربعة أسطر

1. **خطّط:** `tastir plan` يحوّل النية (`intent.json`) إلى عقد، ولكل قيمة فيه اشتقاق.
2. **ابنِ** الصفحة بقيم العقد.
3. **قِس:** `tastir measure` يرسم الصفحة في Chromium ويكتب «المشهد».
4. **افحص:** `tastir check` يحكم على المشهد بالعقد: مخالفة، أو مطابقة، أو امتناع.

وللمخالفة التي يحسمها العقد: `tastir repair` يعدّل **نسخة** من الصفحة، ويعيد قياسها، ويقبل التعديل أو يرفضه بسببه.

## المنصات

بُنيت المكتبة وحزمها وجُرِّبت على **macOS (معالج Apple، arm64)، وLinux (x86_64 وaarch64)، وWindows (x86_64)**، بـChromium 159.0.8154.6. ويحتاج ثنائي Linux وعجلته إلى glibc 2.28 فأحدث، وجُرِّبا على Ubuntu 24.04.

**ولم يُجرَّب إلا على macOS:** دقة القياس مقابل رسم المتصفح، وبوابات القبول، وحلّ خطوط النظام. **ومهلة أدوات MCP على Windows لم تُختبر.** والتفصيل في [مصفوفة القدرات](../../capabilities.md#المنصات).

وأوامر هذا الدليل مكتوبة بصيغة macOS وLinux.

## التثبيت من المصدر

**ما تحتاجه:**

| للـ… | تحتاج |
|---|---|
| سطر الأوامر وخادم MCP (التحقق والفحص والتخطيط) | Rust بالنسخة المثبّتة في `rust-toolchain.toml` (1.96.1)، ويختارها `rustup` وحده |
| قياس الصفحات والإصلاح | ومعه Node 24.16 أو أحدث، وChromium headless shell بناء 1255 |
| Python | ومعه Python 3.10 أو أحدث (جُرّب 3.12)، وmaturin 1.16.0 |

**سطر الأوامر وخادم MCP:** من جذر المستودع.

```bash
cargo build --release --locked -p tastir-cli
```

الملف التنفيذي `target/release/tastir`. وأمثلة هذا الدليل تفترض أنه في `PATH`:

```bash
export PATH="$PWD/target/release:$PATH"
```

**المسبار** (لقياس الصفحات والإصلاح):

```bash
npm --prefix probe ci
```

```bash
node probe/node_modules/playwright-core/cli.js install chromium-headless-shell
```

الأمر الثاني ينزّل المتصفح الذي يتوقعه المسبار، ولا يلزم إن كان على جهازك.

**Python:** خطواته في [python.md](python.md).

## التثبيت من الحزم

للإصدار 0.1.0 أربع حزم **تبنيها على جهازك**، ولم تُنشر في أي سجل:

```bash
python3.12 -m venv .venv-py
.venv-py/bin/pip install maturin==1.16.0
bash scripts/package.sh
```

السطران الأولان لعجلة Python. ويحتاج البناء أيضًا Node 24.16 أو أحدث مع npm، واتصالًا بالشبكة. والمخرجات في `target/package/dist/`، ومعها بصماتها في `SHA256SUMS`.

ثم ثبّت ما تحتاجه من مجلد مشروعك، وضع مسار المستودع مكان `/path/to/tastir`. واسما ملفَّي Python وسطر الأوامر أدناه لـmacOS، واسماهما على منصتك تجدهما في `target/package/dist/`:

| الحزمة | التثبيت |
|---|---|
| النواة لـJavaScript | `npm install /path/to/tastir/target/package/dist/tastir-core-0.1.0.tgz` |
| المسبار | `npm install /path/to/tastir/target/package/dist/tastir-probe-0.1.0.tgz` |
| Python | `pip install /path/to/tastir/target/package/dist/tastir-0.1.0-cp310-abi3-macosx_11_0_arm64.whl` |
| سطر الأوامر | `tar -xzf /path/to/tastir/target/package/dist/tastir-0.1.0-aarch64-apple-darwin.tar.gz`، ثم ضع المجلد المفكوك في `PATH` |

- **الثنائي غير موقّع، ولا موثَّق من Apple.**
- **عجلة Python** تعلن 3.10 فأحدث، وجُرِّبت على 3.12 وحده.

### بعد النشر

حين يُنشر الإصدار تصير الأوامر `pip install tastir` و`npm install @tastir/core` و`npm install @tastir/probe`. **لا تشغّلها اليوم:** لم يُنشر شيء، والأسماء لم تُحجز، فما قد تجده بها في سجلٍّ ليس تسطير.

## أين التفاصيل

- [صيغ البيانات ومخططاتها](../../formats/README.md): المشهد، والعقد، والنتائج، والنية، وتقرير التخطيط.
- [مصفوفة القدرات](../../capabilities.md): ما المستقر، وما التجريبي، وما ليس في 0.1.
- [المسرد](../../glossary.md).
