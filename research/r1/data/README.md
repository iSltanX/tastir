# بيانات R1

**لا بيانات بشرية هنا حتى الآن.** والجمع مغلق حتى يعتمد سلطان [`../PREREGISTRATION.md`](../PREREGISTRATION.md) ويفتحه في `../app/collection.js`.

| المجلد | ما يوضع فيه | متتبَّع؟ |
|---|---|---|
| `raw/` | ملفات الجلسات كما ينزّلها التطبيق: `r1-<الرمز>.json` (`tastir.r1.session/0.1`) | **لا، أبدًا** |
| `released/` | جلسات من وافق على النشر، بعد حذف الرمز، بقرار سلطان بعد التحليل | نعم، بقراره |

التفاصيل والأنماط المقترحة للاستثناء من التتبع في [`../RECRUITMENT-ETHICS.md`](../RECRUITMENT-ETHICS.md) §6.

**التحليل** (من `research/r1/`):

```bash
../.venv/bin/python -m r1.analysis data/raw/*.json --out results
```

يكتب `results/results.json` (لكل مشارك: لا يُتتبَّع) و`results/summary.json` (المجاميع وحدها). ويرفض خلط ملفات المحاكاة بالبشرية، والملفات المصنوعة بمثيرات أخرى.
