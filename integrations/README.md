# أسطح البوابة (P2.3)

ثلاثة أسطح فوق الدوال الخالصة نفسها، تعطي الجواب نفسه بالبناء: الشيفرة المشتركة في `crates/lutea-surface` ([ADR-0014](../docs/adr/0014-gateway-surfaces.md)).

| السطح | ما هو | كيف يُستعمل |
|---|---|---|
| **سطر الأوامر** | `lutea measure` و`check` و`verify` و`repair` و`validate` | `--max-bytes n\|agent` على الأوامر الأربعة الأولى: حدّ لحجم المخرج المطبوع، وقطع صريح حتمي ([صيغة المغلّف](../docs/formats/README.md#ميزانية-الحجم-والمغلّف-المقطوع-p23)) |
| **خادم MCP** | `lutea mcp`، JSON-RPC على stdio | أدوات `validate` و`check` و`verify` و`measure` و`repair` بمخططات مدخلات مغلقة، وحدّ افتراضي 32768 بايتًا للوكلاء (`max_bytes`) |
| **مهارة الوكيل** | [`agent-skill/lutea/SKILL.md`](agent-skill/lutea/SKILL.md) | تعلّم الوكيل الحلقة: خطّط ← ابنِ ← قِس ← افحص ← أصلِح ← تحقّق، وكيف يقرأ الحالات الثلاث والتشخيصات |
| **Python** | `crates/lutea-py` (PyO3، يبنيه maturin) | `lutea.validate` و`check` و`verify` و`measure_text` و`truncate` و`Conformance` |

## خادم MCP

```json
{"mcpServers": {"lutea": {"command": "lutea", "args": ["mcp"], "env": {"LUTEA_PROBE": "/المسار/إلى/probe/src/cli.ts"}}}}
```

`validate` و`check` و`verify` لا تحتاج غير الملف التنفيذي. و`measure` و`repair` تشغّلان المسبار (`node` و`npm --prefix probe ci` وChromium). ولا يكتب `repair` فوق صفحة المستخدم إلا بـ`in_place: true` (ADR-0007).

## ربط Python

```bash
python3.12 -m venv .venv-py                       # مستثناة من git
.venv-py/bin/pip install maturin==1.16.0          # النسخة المثبتة المختبرة
VIRTUAL_ENV=$PWD/.venv-py PATH=$PWD/.venv-py/bin:$PATH \
  maturin develop --release --locked -m crates/lutea-py/Cargo.toml
.venv-py/bin/python -c "import lutea; print(lutea.__version__)"
```

الدوال تقبل نص JSON أو كائنات Python، وتعيد النص نفسه الذي يطبعه سطر الأوامر (أو كائنًا بـ`as_object=True`):

```python
import lutea
findings = lutea.check(scene, contract)                 # lutea.findings/0.2 نصًّا
short = lutea.check(scene, contract, max_bytes=4000)    # مقطوعة صراحةً، المخالفات أولًا
```

## المطابقة

`bash scripts/conformance.sh` يشغّل حزمة المطابقة (849 حالة) على Rust الأصلي وwasm32 وMCP (`tools/conformance-mcp.py`) وPython (`tools/conformance-py.py`)، ويقارن السجلات بـ`cmp`: متطابقة بايتًا ببايت. وخطوة Python تُتخطّى بإعلان صريح إن لم توجد البيئة (`LUTEA_PY_REQUIRED=1` يجعل التخطي فشلًا).
