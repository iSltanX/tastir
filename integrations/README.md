# طرق الاستعمال والتكاملات

[العربية](#العربية) · [English](#english)

## العربية

طرق استعمال تسطير (Tastir) كلها تستدعي الشيفرة المشتركة نفسها (`crates/tastir-surface`، [ADR-0014](../docs/adr/0014-gateway-surfaces.md))، فتعطي الجواب نفسه. واختبارات المطابقة (953 حالة) تقارن أجوبة النواة وwasm32 وMCP وPython بايتًا ببايت:

```bash
bash scripts/conformance.sh
```

ويحتاج Python فيه `oracle/requirements.txt` (يُسمّى في `PYTHON`)، وNode، وبيئة maturin في `.venv-py`. وبلا هذه البيئة تُتخطّى مقارنة Python، ويذكر السكربت ذلك.

| الطريقة | ما هي | دليلها |
|---|---|---|
| سطر الأوامر | `tastir validate` و`plan` و`measure` و`check` و`repair` و`verify` | [cli.md](../docs/guide/ar/cli.md) |
| خادم MCP | `tastir mcp`، والأوامر الستة نفسها أدواتٍ فيه | [mcp.md](../docs/guide/ar/mcp.md) |
| Python | `validate` و`plan` و`check` و`verify` و`measure_text` و`truncate` | [python.md](../docs/guide/ar/python.md) |
| `@tastir/core` | النواة لـJavaScript (wasm32) | [npm-core.md](../docs/guide/ar/npm-core.md) |
| **مهارة الوكيل** | تعلّم الوكيل الحلقة: خطّط ← ابنِ ← قِس ← افحص ← أصلِح ← تثبّت | [`agent-skill/tastir/SKILL.md`](agent-skill/tastir/SKILL.md) |

### مهارة الوكيل

ملف تعليمات بالإنجليزية يقرؤه الوكيل: متى يستعمل تسطير، وكيف يقرأ الحالات الثلاث، وما لا يجوز له أن يدّعيه، وما التجريبي. وإن كان وكيلك يقرأ المهارات من مجلد، فانسخ المجلد `agent-skill/tastir/` إلى مجلد مهاراته، ثم اربط [خادم MCP](../docs/guide/ar/mcp.md#الإعداد) أو ضع `tastir` في `PATH`.

---

## English

Tastir's surfaces call the same shared code (`crates/tastir-surface`, [ADR-0014](../docs/adr/0014-gateway-surfaces.md)), so they give the same answer. The conformance suite (953 cases) compares the answers of the core, wasm32, MCP and Python byte for byte:

```bash
bash scripts/conformance.sh
```

It needs a Python with `oracle/requirements.txt` (named in `PYTHON`), Node, and a maturin environment in `.venv-py`. Without that environment the Python comparison is skipped, and the script says so.

| Surface | What it is | Guide |
|---|---|---|
| Command line | `tastir validate`, `plan`, `measure`, `check`, `repair`, `verify` | [cli.md](../docs/guide/en/cli.md) |
| MCP server | `tastir mcp`, with the same six verbs as tools | [mcp.md](../docs/guide/en/mcp.md) |
| Python | `validate`, `plan`, `check`, `verify`, `measure_text`, `truncate` | [python.md](../docs/guide/en/python.md) |
| `@tastir/core` | The core for JavaScript (wasm32) | [npm-core.md](../docs/guide/en/npm-core.md) |
| **Agent skill** | Teaches an agent the loop: plan → build → measure → check → repair → verify | [`agent-skill/tastir/SKILL.md`](agent-skill/tastir/SKILL.md) |

### The agent skill

An instruction file for the agent: when to use Tastir, how to read the three outcomes, what it must not claim, and what is experimental. For an agent that loads skills from a directory, copy `agent-skill/tastir/` into its skills directory, then connect the [MCP server](../docs/guide/en/mcp.md#setup) or put `tastir` on its `PATH`.
