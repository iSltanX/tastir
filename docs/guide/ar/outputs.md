# المخرجات: SARIF وسقف الحجم

[English](../en/outputs.md) · العربية · [فهرس الدليل](README.md)

## SARIF

يكتب `check` نتائجه بصيغة [SARIF 2.1.0](https://docs.oasis-open.org/sarif/sarif/v2.1.0/sarif-v2.1.0.html)، التي تقرؤها أدوات فحص الشيفرة.

```bash
mkdir -p build
tastir check examples/research/drift.scene.json examples/research/template.contract.json \
  --format sarif > build/drift.sarif
```

وفي MCP: `"format": "sarif"`. وفي Python: `format="sarif"`.

**ما يقابل نتائج تسطير في SARIF:**

| في تسطير (Tastir) | في SARIF |
|---|---|
| مخالفة | `kind: "fail"`، ومستواها شدة القاعدة |
| مطابقة | `kind: "pass"` |
| امتناع عن الحكم لأن العقد نحّى القاعدة (استثناء، أو قيمة مقترحة) | `kind: "notApplicable"` |
| امتناع عن الحكم لسبب آخر | `kind: "open"` |

وموقع كل نتيجة هو موضع العنصر في مستند المصدر (`logicalLocations`)، والنتيجة كاملة في `properties.tastir`.

**التحقق من الصحة:** اجتاز المخرج، كاملًا ومقصَّرًا، مخطط OASIS 2.1.0 وأداة Microsoft SARIF Multitool 5.10.0 (`scripts/surface-verify.sh`). ويبقى منها تحذيران إرشاديان: `SARIF2005` (لا `informationUri`) و`SARIF2017` (لا `region`).

## سقف الحجم: `--max-bytes`

بيانات المشهد الواحد قد تبلغ مئات الكيلوبايتات، وسياق الوكيل محدود. فسقف الحجم يقصّر المخرج **ويذكر ما حذف منه**.

| الطريقة | كيف يُطلب | الافتراضي |
|---|---|---|
| سطر الأوامر، في `measure` و`check` و`plan` و`verify` و`repair` | `--max-bytes n` أو `--max-bytes agent` | بلا سقف |
| MCP | `max_bytes` | 32768 |
| Python | `max_bytes=n` | بلا سقف |
| `@tastir/core` | `maxBytes: n` | بلا سقف |

و`agent` تعني 32768 بايتًا، والصفر يلغي السقف. **والملفات التي تطلب كتابتها** (`--out` و`--contract` و`--report`…) **كاملة دائمًا.**

```bash
tastir check examples/research/drift.scene.json examples/research/template.contract.json --max-bytes 3000
```

المستند الكامل 20459 بايتًا، فيعود داخل مغلّف `tastir.truncated/0.1`. وهذا أوله، مختصرًا:

```json
{
  "format": "tastir.truncated/0.1",
  "budget": {
    "complete": false,
    "full_bytes": 20459,
    "hint": "ask again without a budget: --max-bytes 0 on the command line, max_bytes 0 in MCP and Python",
    "max_bytes": 3000,
    "omitted": [
      {"path": "/findings", "total": 20, "kept": 1, "omitted": 19,
       "omitted_by_class": {"pass": 17, "violation": 2}}
    ],
    "order": "violations, then abstentions and diagnostics, then passes; the document's order within each"
  },
  "document": "…"
}
```

- **الأهم يبقى أولًا:** المخالفات في النتائج، والقيود المتعذّرة في التخطيط، والآثار الجانبية في التثبّت من التعديل.
- **الخلاصة تبقى كاملة،** فتعرف أن هناك مخالفتين لم ترهما.
- **العنصر يبقى كاملًا أو يُحذف كله،** ولا يُقطع من وسطه.
- **المدخل نفسه والسقف نفسه يعطيان البايتات نفسها.**
- **في MCP يشمل السقف الملاحظات** التي تعود بجانب المستند. فإن لم تتسع قُصّرت سطرًا سطرًا، وذكر سطر منها كم حُذف.

### في تقرير التخطيط

**العقد داخل التقرير لا يُقصَّر،** لأن عقدًا ناقص الاشتقاقات غير صالح. فقد يتجاوز المخرج السقف، ويذكر ذلك في `budget.below_minimum: true`. وإن أردت العقد وحده فاكتبه في ملف: `--contract` في سطر الأوامر، و`contract_out` في MCP.

مثال الواجهات تحت `--max-bytes agent`:

```bash
tastir plan examples/intent/ui-bilingual.intent.json --profile examples/profiles/ui.profile.json --max-bytes agent
```

يعود في 32619 بايتًا والعقد فيه كامل، وتُحذف بنود إمكان التنفيذ الخمسة عشر كلها، ومنها البندان المتعذّران. و`omitted_by_class` يعدّهما، والخلاصة تقول `"infeasible": 2`.

والصيغة كاملة في [صيغ البيانات](../../formats/README.md#سقف-الحجم-والمغلّف-المقطوع-p23).
