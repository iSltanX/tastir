# الأرشيف البحثي لتسطير (Tastir)

هذا المجلد يجمع المرحلة البحثية كاملة (اكتملت في 2026-12-09) بعد توحيدها من أربعة مجلدات. المادة محفوظة بنصّها، ولم يُعدَّل فيها إلا المسارات التي كانت تشير إلى مواقعها القديمة (السجل في `.agent-internal/consolidation/rewrite-log.json`). والحكم الذي بُني عليها في [`docs/charter.md`](../docs/charter.md).

> **أرشيف خاص:** `archive/` و`decisive/`، وما يُحال إليه تحت `.agent-internal/`، غير متتبَّعة في المستودع. هي أدلة في أرشيف خاص لا يُنشر، ويُطلب من المؤلف.

**المسارات البحثية الجديدة** (`v0/` و`r1/` و`r2/`) متتبَّعة، ولا تشملها قاعدة القراءة فقط أدناه. وكلها محفوظة لما بعد الإصدار 0.1.

**هذه النسخة الوحيدة:** حُذفت المجلدات المصدرية الأربعة في 2026-12-09 بموافقة سلطان، بعد التحقق من اكتمال النقل وإعادة إنتاج التجارب من المشروع وحده. و`archive/` و`decisive/` **للقراءة فقط** (`chmod -R a-w`)، فلا تعدّلهما أداة ولا تجربة. و`MANIFEST.sha256` يحمل بصمة كل ملف فيهما. وهو بيان ذلك الأرشيف الخاص، فلا ينجح `shasum -a 256 -c` عليه إلا عند من معه الأرشيف.

## المحتوى ومصدره

| المجلد | المحتوى | المصدر الأصلي (حُذف في 2026-12-09) |
|---|---|---|
| `archive/visual-geometry/` | الحزمة البحثية الأساسية: التقرير، والقرارات المقترحة، وتدقيق 45 مرجعًا، والمنافسون، والمقاييس البحثية، والطباعة، وUEyes، والتجارب، و19 مستودعًا مرجعيًّا في `sources/` | `/Volumes/iSltanXx/lutea/visual-geometry` (ونسخته المطابقة في `Lutea2`) |
| `archive/study-a/` | الدراسة A: التصور والخطة (`plan/`)، والتجارب E1–E4 ونواة Rust وWASM (`evidence/`) | `/Volumes/iSltanXx/lutea/.agent-internal/` |
| `archive/study-b/` | الدراسة B: القراءة النقدية وإعادة التأسيس الرياضية، والنواة `lattice.py`، والتجارب lattice وglyph وcorpus | `/Volumes/iSltanXx/Lutea2/.agent-internal/independent-study/` |
| `archive/final-review/` | المراجعة النهائية المستقلة: التقرير التأسيسي، وإعادة الإنتاج، والتجارب X1–X3، ولقطات سلامة المصادر | `/Volumes/iSltanXx/Lutea-Final-Review/` |
| `decisive/` | تجربتا الحسم D1 وD2 (جديدتان في جولة التوحيد) | — |
| [`env/`](env/) | إعادة بناء البيئات: `requirements-research.txt`، و`package.json`، و`setup.sh`، و`artifacts.lock.json` | — |
| [`v0/`](v0/) | بوابة الصلاحية V0: المنهجية، والأدوات، والتسجيل المسبق (مسودة)، والتشغيل التجريبي. محفوظة للمسار البحثي بعد الإصدار 0.1 ([ADR-0019](../docs/adr/0019-product-readiness-apart-from-extended-validation.md))، ولا بيانات بشرية | جديد (2026-12-10) |
| [`r1/`](r1/) | تجربة R1 (هدف التوسيط العربي): التسجيل المسبق (مسودة)، ومولّد المثيرات بنواة تسطير، وتطبيق التجربة المغلق، والمحاكاة، والتحليل. والبيانات الخام خارج التتبع | جديد (2026-12-10) |
| [`r2/`](r2/) | R2 (الاستنتاج مسودةً): الطريقتان، والتحليل التطويري الاستكشافي على X1 وX2، والتسجيل المسبق (مسودة)، وأدوات الالتقاط والوسم. والمحتوى الملتقط خارج التتبع | جديد (2026-12-10) |

`/Volumes/iSltanXx/Lutea3` كان فارغًا، فلم يُنقل منه شيء.

**ملاحظة على التقارير المؤرشفة:** تذكر التقارير مواقعها القديمة بوصفها وقائع تاريخية (ما فُحص وأين). تبقى النصوص كما كُتبت، وتقابلها المواقع الجديدة في الجدول أعلاه.

## ما لم يُنقل، ولماذا

| ما استُبعد | السبب | كيف يُستعاد |
|---|---|---|
| `Lutea2/.agent-internal/env/` (190 ميغابايت) | بيئة Python افتراضية قابلة لإعادة التثبيت | `bash research/env/setup.sh` |
| `visual-geometry/tools/python-wheels/` (14 حزمة) | من PyPI، وبصمة كل ملف مطابقة لـPyPI (تحقق 2026-12-09) | `setup.sh --with-tools` يجلبها ويتحقق من كل بصمة |
| `visual-geometry/tools/impeccable-cli-darwin-arm64-0.1.35.tgz` | الحزمة `@impeccable/cli-darwin-arm64@0.1.35` على npm، وبصمتاها sha1 وsha512 مطابقتان | `setup.sh --with-tools` |
| `visual-geometry/tools/git-lfs.zip` | git-lfs 3.7.1 من GitHub، وبصمته مطابقة لما ينشره GitHub | `setup.sh --with-tools` |
| `.DS_Store` و`__pycache__` و`*.pyc` | ملفات نظام وتخزين مؤقت | تُولَّد تلقائيًّا |

**وأُبقي عمدًا:** `tools/galen-bin-2.4.4.zip` (لا ينشر GitHub بصمة لهذا الإصدار، فلا يمكن التحقق من نسخة جديدة)، و`tools/macos-arm64/` (ثنائيات بُنيت محليًّا من المصادر، وليست في سجل عام)، و`sources/` كاملًا (لقطات المستودعات عند المراجعات المدروسة، والاستعادة من GitHub تعتمد على بقاء المستودعات).

**أسرار وبيانات اعتماد:** فُحصت المجلدات المصدرية كلها بـgitleaks. لا يوجد سرّ يخص المشروع أو صاحبه. الإنذارات الستة كلها داخل شيفرات أطراف ثالثة منشورة في `sources/` (معرّفات في شيفرة مصغّرة، ومفتاح عام لإضافة متصفح، ورمز اختباري، ومفتاح IndexNow عام)، وملفات `.env.example` قوالب منشورة. تبقى كما هي داخل الأرشيف المورَّد، وهو خارج التتبع.

## التراخيص

| المادة | الترخيص | المرجع |
|---|---|---|
| الشيفرة والتقارير التي كتبتها الدراسات (التجارب، والنواة التجريبية، والوثائق) | `MIT OR Apache-2.0` كبقية المشروع، عند نشر أي جزء منها بعد مراجعة `REUSE.md`. والأرشيف خاص وخارج التتبع حتى ذلك | [ADR-0009](../docs/adr/0009-licensing-and-publication.md) |
| `archive/visual-geometry/sources/` (19 مستودعًا) | تراخيص كل مستودع في شجرته. ومنها ما لا رخصة نقل له (PosterLayout) | `archive/visual-geometry/sources/index.json` (العنوان، والالتزام، وبصمة الشجرة)، و`audit/REUSE.md` و`audit/repositories.json` |
| خطوط IBM Plex Sans وIBM Plex Sans Arabic وNoto Sans Arabic | SIL Open Font License 1.1 | `archive/visual-geometry/type/fonts/*-OFL.txt` |
| بيانات UEyes (27 ملصقًا وخرائط النظر) | CC BY 4.0، الإسناد إلى Jiang وزملائه | `archive/visual-geometry/hierarchy/README.md`، و[سجل البيانات](https://doi.org/10.5281/zenodo.8010312) |
| مقالة Hübner وFillinger (2016) | CC BY | `archive/visual-geometry/inputs/publications/` |
| Galen 2.4.4 | Apache-2.0 | `archive/visual-geometry/tools/galen-bin-2.4.4.zip` |
| ثنائيات `tools/macos-arm64/` (constraint وraqim-justify وshaperglot) | تراخيص مصادرها (Kiwi وRaqim Kashida وShaperglot) | `archive/visual-geometry/type/README.md` و`audit/REUSE.md` |

**لا يُنشر الأرشيف كما هو.** ما يُنشر منه يمر بمراجعة `REUSE.md` أولًا.

## إعادة الإنتاج

```bash
bash research/env/setup.sh
```

```bash
bash research/reproduce.sh
```

```bash
shasum -a 256 -c research/MANIFEST.sha256 --quiet
```

الأمر الثاني ينسخ المادة إلى مجلد مؤقت (لأن الأرشيف للقراءة فقط)، ويشغّل فيه 17 تجربة حتمية، ويقارن مخرجاتها بالأدلة المؤرشفة. والثالث يتحقق من أن الأرشيف لم يتغير. وللتشغيل اليدوي لمادة بعينها: انسخها مع `visual-geometry/type/fonts` إلى مجلد مؤقت بالبنية نفسها، ثم شغّل أوامرها التالية من هناك:

| المادة | الأوامر |
|---|---|
| الحزمة الأساسية، المسار السريع | `research/.venv/bin/python research/archive/visual-geometry/reproduce.py <مجلد-جديد>` |
| الحزمة الأساسية، المسار الكامل | `archive/visual-geometry/REPRODUCE.md` §2 (يحتاج المتصفح وresvg وPoppler ومترجم C++) |
| الدراسة B | من `archive/study-b/`: `../../.venv/bin/python exp_lattice.py` ثم `exp_glyph.py` ثم `exp_corpus.py` (الأخير يمسح خطوط الجهاز) |
| الدراسة A | من `archive/study-a/evidence/2026-12-09-independent-study/`: `e1_scale_mdl.py` و`e1b_peer_fusion.py` و`e2_ink_bounds.py` و`e4_compare.py`، ونواة E3 بـ`cargo run --release --offline --manifest-path e3-rust-spike/Cargo.toml` |
| المراجعة النهائية | `archive/final-review/report/إعادة-الإنتاج.md` |
| تجربتا الحسم | `decisive/README.md` |

**المسبارات في المتصفح** (E4 وX2 وD2) تحتاج `setup.sh --with-node`، ثم `LUTEA_PLAYWRIGHT_CORE=research/env/node_modules/playwright-core` (باسمه التاريخي، فمسبارات الأرشيف تقرؤه به، ADR-0021). والتقاط X2 من مواقع حيّة لا يعيد الأرقام نفسها، والخام المحفوظ هو المرجع.

**بيئة القياس:** macOS 27.2 على Apple Silicon، وPython 3.12.16، وRust 1.96.1، وNode 24.16.0، وChromium headless shell 159.0.8154.6 (المراجعة 1255).
