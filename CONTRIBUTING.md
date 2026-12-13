# المساهمة في تسطير · Contributing to Tastir

[العربية](#العربية) · [English](#english)

## العربية

يسعدني أن تساهم في تسطير (Tastir): ببلاغ عن خلل، أو بنتيجة رأيتها خاطئة، أو بإصلاح، أو بتحسين في التوثيق.

### قبل أن تبدأ

- **خلل أو نتيجة خاطئة:** افتح قضية (issue) واختر قالبها. وأنفع ما ترفقه أصغر صفحة أو ملف يُظهر المشكلة.
- **تغيير كبير** (صيغة بيانات، أو قاعدة فحص جديدة، أو اعتمادية جديدة): افتح قضية قبل أن تكتب الشيفرة، لنتفق على شكله.
- **ثغرة أمنية:** لا تفتح لها قضية عامة. طريقة الإبلاغ في [`SECURITY.md`](SECURITY.md).

### لغة المساهمة

اكتب القضايا وطلبات الدمج ورسائل الالتزام بالعربية أو بالإنجليزية، بأيّهما تكتب أوضح. والمصطلحات العربية في [المسرد](docs/glossary.md).

### البناء

تحتاج Rust (ويختار `rustup` النسخة المثبّتة في `rust-toolchain.toml` وحده)، وPython 3 للفحوص. والأوامر هنا بصيغة macOS وLinux، وتُشغَّل من جذر المستودع.

```bash
cargo build --release --locked -p tastir-cli
```

### الفحوص

**شغّل هذا قبل كل طلب دمج:**

```bash
bash scripts/ci.sh
```

يفحص التنسيق وclippy، ويشغّل الاختبارات، ويبني wasm32، ويطابق المخططات المولَّدة والتراخيص والعيّنات.

**وإن مسّ تغييرك ناتجًا يخرجه تسطير** (قياسًا، أو فحصًا، أو تخطيطًا) فشغّل اختبارات المطابقة. تحتاج Node 24.16 أو أحدث، وبيئة Python 3.12:

```bash
python3.12 -m venv .venv
```

```bash
.venv/bin/pip install -r oracle/requirements.txt
```

```bash
PYTHON=.venv/bin/python bash scripts/conformance.sh
```

وخطوة ربط Python تُتخطّى إن لم تُعدَّ بيئتها، ويقول السكربت ذلك في مخرجه. لإعدادها:

```bash
python3.12 -m venv .venv-py && .venv-py/bin/pip install maturin==1.16.0
```

**وإن غيّرت المسبار** (`probe/`) فشغّل فحصه. وصفحات المتصفح فيه تحتاج Chromium headless shell بناء 1255:

```bash
bash scripts/probe.sh
```

**وإن مسّ تغييرك حبر النص** (المسبار، أو `crates/tastir-core/src/fragment.rs`، أو تشكيل النص) فقارنه برسم المتصفح. فالمرجع المستقل مكتوب من تعريف التحويل نفسه، ولا يكشف خطأً فيه:

```bash
bash scripts/ink-gate.sh
```

وعلى Linux بلا user namespaces (حاوية Docker عادية، أو Ubuntu 23.10 وما بعدها كما تأتي) تفشل اختبارات المتصفح في `probe/test/sandbox.test.ts` عمدًا، لأن Chromium لا يجد عزله. فشغّلها في جهاز افتراضي أو بيئة يُتاح فيها العزل. ولا يحلّ ذلك `TASTIR_PROBE_NO_SANDBOX=1`: يُسقط اختبار «العزل مفعّل افتراضيًّا». ورفع قيد AppArmor (`kernel.apparmor_restrict_unprivileged_userns=0`) يُضعف حماية النظام كله، فلا تفعله إلا على جهاز للاختبار.

### شرط القبول الأول: المطابقة

تسطير يعطي الجواب نفسه بايتًا ببايت من سطر الأوامر، وwasm32، وخادم MCP، وPython. و[اختبارات المطابقة](conformance/README.md) تحرس ذلك، ومعها مرجع مستقل بلغة Python في `oracle/` يُقارَن به ناتج النواة.

- تغيير السلوك يأتي بحالة مطابقة تُثبته.
- وحين تغيّر حسابًا له نظير في `oracle/`، فاكتب نظيره من وصف الطريقة، لا بنقل شيفرة Rust. فاستقلال المرجع هو ما يجعل المقارنة تكشف الخطأ.
- حالات المطابقة يولّدها `conformance/generate.py` من أرشيف بحثي محلي ليس في المستودع. فلا تعدّلها بيدك، واذكر في طلب الدمج الحالة التي يحتاجها تغييرك.

### شرط القبول الثاني: العربية

العربية في تسطير معيار للقبول، وتخضع لمعايير الدقة نفسها التي تخضع لها اللاتينية.

- ما يمسّ النص أو التخطيط يأتي باختبار عربي، لا لاتيني وحده.
- في كل نوع من اختبارات المطابقة، لا تقل الحالات العربية عن اللاتينية. والمشغّل يرفض ما يكسر هذه القاعدة.
- ما يمسّ الاتجاه يُختبر من اليمين إلى اليسار ومن اليسار إلى اليمين.

### وقبل أن ترسل

- **المولَّد لا يُعدَّل بيده.** المخططات: `cargo run -p tastir-cli --locked -- schema --out schemas`. وإشعارات الأطراف الثالثة: `python3 tools/check_licenses.py --write-notices`.
- **الاعتماديات الجديدة** برخصة MIT أو Apache-2.0 أو Unicode-3.0 أو Zlib ([ADR-0009](docs/adr/0009-licensing-and-publication.md)).
- **ما يقوم على حكم لم يُعايَر على بشر** يُوسم تجريبيًّا في [مصفوفة القدرات](docs/capabilities.md).
- **تغيير قرار معتمد** يحتاج سجل قرار جديدًا في [`docs/adr/`](docs/adr/README.md).
- **التوثيق بلغتين:** ما تغيّره في الدليل العربي غيّره في الإنجليزي، والعكس. وإن كتبت بإحداهما وحدها فقل ذلك في طلب الدمج.

### التعامل

النقاش هنا على العمل لا على صاحبه. اكتب باحترام، وما فيه إساءة يُحذف.

### الترخيص

تسطير مرخَّص بـ`MIT OR Apache-2.0`. وأي مساهمة تُقدَّم عمدًا لإدراجها في تسطير تُرخَّص بالترخيص المزدوج نفسه، ما لم يُنصّ على غير ذلك.

---

## English

Contributions to Tastir are welcome: a bug report, a result you believe is wrong, a fix, or better documentation.

### Before you start

- **A bug or a wrong result:** open an issue and pick its template. The most useful attachment is the smallest page or file that shows the problem.
- **A large change** (a data format, a new check rule, a new dependency): open an issue before writing the code, so we agree on its shape.
- **A security vulnerability:** do not open a public issue. See [`SECURITY.md`](SECURITY.md).

### Language

Write issues, pull requests and commit messages in Arabic or English, whichever you write more clearly.

### Build

You need Rust (`rustup` picks the version pinned in `rust-toolchain.toml`) and Python 3 for the checks. The commands below are for macOS and Linux, run from the repository root.

```bash
cargo build --release --locked -p tastir-cli
```

### Checks

**Run this before every pull request:**

```bash
bash scripts/ci.sh
```

It checks formatting and clippy, runs the tests, builds wasm32, and verifies the generated schemas, the licences and the examples.

**If your change touches anything Tastir outputs** (measuring, checking or planning), run the conformance suite. It needs Node 24.16 or later and a Python 3.12 environment:

```bash
python3.12 -m venv .venv
```

```bash
.venv/bin/pip install -r oracle/requirements.txt
```

```bash
PYTHON=.venv/bin/python bash scripts/conformance.sh
```

The Python binding step is skipped when its environment is missing, and the script says so. To set it up:

```bash
python3.12 -m venv .venv-py && .venv-py/bin/pip install maturin==1.16.0
```

**If you changed the probe** (`probe/`), run its checks. The browser pages need Chromium headless shell build 1255:

```bash
bash scripts/probe.sh
```

**If your change touches the ink of text** (the probe, `crates/tastir-core/src/fragment.rs`, or shaping), compare it with the browser's raster. The oracle is written from the same definition of the conversion, so it cannot catch a mistake in it:

```bash
bash scripts/ink-gate.sh
```

On Linux without user namespaces (a plain Docker container, or Ubuntu 23.10 and later as installed), the browser tests in `probe/test/sandbox.test.ts` fail on purpose, because Chromium finds no sandbox. Run them in a virtual machine or an environment that allows the sandbox. `TASTIR_PROBE_NO_SANDBOX=1` does not solve it: the test that the sandbox is on by default then fails. Lifting the AppArmor restriction (`kernel.apparmor_restrict_unprivileged_userns=0`) weakens the whole system's protection, so do it only on a machine kept for testing.

### First requirement: conformance

Tastir gives byte-identical answers from the command line, wasm32, the MCP server and Python. The [conformance suite](conformance/README.md) holds it to that, together with an independent Python reference in `oracle/` that the core is compared against.

- A change in behaviour comes with a conformance case that proves it.
- When you change a computation that has a counterpart in `oracle/`, write that counterpart from the description of the method, not by porting the Rust. The comparison only catches mistakes while the reference stays independent.
- The cases are generated by `conformance/generate.py` from a local research archive that is not in the repository. Do not edit them by hand; say in your pull request which case your change needs.

### Second requirement: Arabic

Arabic is a first-class acceptance case in Tastir, held to the same precision as Latin.

- Anything that touches text or layout comes with an Arabic test, not a Latin one alone.
- In every kind of conformance case, Arabic cases are never fewer than Latin ones. The runner rejects a suite that breaks this.
- Anything that touches direction is tested both right-to-left and left-to-right.

### Before you send

- **Never edit generated files by hand.** Schemas: `cargo run -p tastir-cli --locked -- schema --out schemas`. Third-party notices: `python3 tools/check_licenses.py --write-notices`.
- **New dependencies** must be licensed MIT, Apache-2.0, Unicode-3.0 or Zlib ([ADR-0009](docs/adr/0009-licensing-and-publication.md)).
- **Anything that rests on a judgement not calibrated with people** is labelled experimental in the [capability matrix](docs/capabilities.en.md).
- **Changing an accepted decision** needs a new decision record in [`docs/adr/`](docs/adr/README.md).
- **The documentation is bilingual:** a change to the English guide goes into the Arabic one, and the other way round. If you can only write one of them, say so in your pull request.

### Conduct

Discuss the work, not the person. Be respectful; abusive content is removed.

### Licence

Tastir is licensed `MIT OR Apache-2.0`. Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in Tastir is dual licensed in the same way, without any additional terms or conditions.
